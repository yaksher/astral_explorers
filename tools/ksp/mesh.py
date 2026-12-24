"""Flatten local KSP models into one centered, Y-up AEM1 mesh per part."""

from dataclasses import dataclass, field
from math import cos, hypot, isfinite, pi, radians, sin, tau
from pathlib import Path
from statistics import median
from struct import Struct, pack
from zlib import crc32

from PIL import Image

from .config import Node, base_variant_index
from .mu import Mu


def _vector(text):
    values = tuple(float(v) for v in text.split(","))
    if len(values) != 3 or not all(map(isfinite, values)):
        raise ValueError(f"invalid vector: {text}")
    return values


def _unit(values):
    length = hypot(*values)
    if not length or not isfinite(length):
        raise ValueError("invalid model direction")
    return tuple(x / length for x in values)


def _cross(a, b):
    x, y, z = a
    i, j, k = b
    return y * k - z * j, z * i - x * k, x * j - y * i


def _dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def _transform(rows, v):
    return _dot(rows[0], v), _dot(rows[1], v), _dot(rows[2], v)


def _product(a, b):
    return tuple(zip(*(_transform(a, column) for column in zip(*b))))


def _rotation(quaternion):
    x, y, z, w = _unit(quaternion)
    return (
        (1 - 2 * (y*y + z*z), 2 * (x*y - w*z), 2 * (x*z + w*y)),
        (2 * (x*y + w*z), 1 - 2 * (x*x + z*z), 2 * (y*z - w*x)),
        (2 * (x*z - w*y), 2 * (y*z + w*x), 1 - 2 * (x*x + y*y)),
    )


def _euler(text):
    # Unity applies Euler angles in Z, X, Y order.
    x, y, z = map(radians, _vector(text))
    rx = ((1, 0, 0), (0, cos(x), -sin(x)), (0, sin(x), cos(x)))
    ry = ((cos(y), 0, sin(y)), (0, 1, 0), (-sin(y), 0, cos(y)))
    rz = ((cos(z), -sin(z), 0), (sin(z), cos(z), 0), (0, 0, 1))
    return _product(ry, _product(rx, rz))


@dataclass
class Pose:
    rows: tuple
    origin: tuple = (0, 0, 0)

    def point(self, v):
        x, y, z = _transform(self.rows, v)
        return x + self.origin[0], y + self.origin[1], z + self.origin[2]

    def child(self, position, rotation, scale):
        x, y, z = scale
        scaled = _product(rotation, ((x, 0, 0), (0, y, 0), (0, 0, z)))
        return Pose(_product(self.rows, scaled), self.point(position))

    def normals(self):
        # Cofactors give the inverse transpose up to a scalar. A reflection
        # also reverses triangle winding, including the handedness change.
        a, b, c = self.rows
        cofactors = _cross(b, c), _cross(c, a), _cross(a, b)
        determinant = _dot(a, cofactors[0])
        if not determinant or not isfinite(determinant):
            raise ValueError("singular mesh transform")
        rows = tuple(tuple(v / determinant for v in row) for row in cofactors)
        return rows, determinant < 0


def _asset(game_data, path, extensions):
    # Older references often end in .mbm or .tga even when shipped as DDS.
    parent = path.parent.resolve()
    if not parent.is_relative_to(game_data):
        raise ValueError("asset path outside GameData")
    siblings = {file.name.lower(): file for file in parent.iterdir()}
    stem = path.stem if path.suffix.lower() in (".mbm", ".mu", ".tga", ".png", ".dds") else path.name
    for ext in extensions:
        candidate = siblings.get(stem.lower() + ext)
        if candidate and candidate.resolve().is_relative_to(game_data) and candidate.is_file():
            return candidate
    raise ValueError(f"missing {extensions[0]} asset for {path.relative_to(game_data)}")


def _texture(directory, source):
    # KSP DDS rows already correspond to Unity's increasing V coordinate.
    # Other images need their top-to-bottom row order reversed.
    with Image.open(source) as image:
        rgb = image.convert("RGB").resize((512, 512), Image.Resampling.LANCZOS)
        if image.format != "DDS":
            rgb = rgb.transpose(Image.Transpose.FLIP_TOP_BOTTOM)
        pixels = rgb.convert("RGBA").tobytes()
    number = crc32(pixels)
    path = directory / f"{number}.rgba"
    if path.exists():
        if path.read_bytes() != pixels:
            raise ValueError("texture ID collision")
    else:
        path.write_bytes(pixels)
    return number


def _wall_section(points, faces, y, directions):
    # Intersect the model with a horizontal plane. Keep the outermost hit
    # along each ray so internal meshes and hollow shells give the same wall.
    radii = [0.0] * len(directions)
    indices = iter(faces)
    for ia, ib, ic in zip(indices, indices, indices, strict=True):
        a, b, c = points[ia], points[ib], points[ic]
        if not min(a[1], b[1], c[1]) <= y < max(a[1], b[1], c[1]):
            continue
        ends = []
        for p, q in ((a, b), (b, c), (c, a)):
            if (p[1] <= y) != (q[1] <= y):
                t = (y - p[1]) / (q[1] - p[1])
                ends.append((p[0] + t * (q[0] - p[0]), p[2] + t * (q[2] - p[2])))
        (x, z), (u, v) = ends
        for i, (dx, dz) in enumerate(directions):
            det = dx * (v - z) - dz * (u - x)
            if abs(det) < 1e-12:
                continue
            t = (x * dz - z * dx) / det
            if -1e-6 <= t <= 1 + 1e-6:
                radii[i] = max(radii[i], (x * v - z * u) / det)
    return sorted(radii)


def _wall_knots(samples, tolerance):
    # Split at the greatest radial interpolation error. This works for both
    # convex and concave profiles and reduces straight walls to two points.
    (top, start), (bottom, end) = samples[0], samples[-1]
    slope = (end - start) / (bottom - top)
    errors = ((abs(r - start - slope * (depth - top)), i)
              for i, (depth, r) in enumerate(samples[1:-1], 1))
    error, split = max(errors, default=(0, 0))
    if error <= tolerance:
        return [samples[0], samples[-1]]
    return (_wall_knots(samples[:split + 1], tolerance)[:-1]
            + _wall_knots(samples[split:], tolerance))


@dataclass
class Model:
    vertices: list = field(default_factory=list)
    indices: list = field(default_factory=list)
    textures: dict = field(default_factory=dict)

    def finish(self, part, radial, factor):
        if not self.indices:
            raise ValueError("model has no visible triangles")
        axes = list(zip(*(v[0] for v in self.vertices)))
        self.center = tuple((max(a) + min(a)) * 0.5 for a in axes)
        self.span, self.height, self.depth = (max(a) - min(a) for a in axes)
        self.width = max(self.span, self.depth)
        if not (0 < self.width < 10000 and 0 < self.height < 10000):
            raise ValueError("invalid model extent")
        if radial:
            return

        # Collars and flanges overlap a neighbor. Align the attachment planes
        # so those details do not leave daylight between the main bodies.
        # Retain the bounds for side-facing sockets and empty shroud space.
        lo, hi = min(axes[1]), max(axes[1])
        for key in ("node_stack_top", "node_stack_bottom"):
            if not (node := part.get(key)):
                continue
            values = node.split(",")
            if len(values) < 6 or abs(float(values[4])) < 0.99:
                continue
            y = float(values[1]) * float(part.get("scale", "1")) * factor
            if key == "node_stack_top" and 0 <= hi - y < self.height / 4:
                hi = y
            elif key == "node_stack_bottom" and 0 <= y - lo < self.height / 4:
                lo = y
        self.center = self.center[0], (lo + hi) / 2, self.center[2]
        self.height = hi - lo

    def wall_profile(self, height, width, *, booster=False):
        """Measure a surface of revolution in the model's attachment frame."""
        points = [tuple(v - o for v, o in zip(p, self.center)) for p, *_ in self.vertices]
        directions = [(cos(tau * i / 24), sin(tau * i / 24)) for i in range(24)]
        depths, radii = [], []
        irregular = 0
        for i in range(65):
            # Cosine spacing resolves round tips and shoulders. Sample just
            # inside the end caps to avoid intersecting coplanar triangles.
            fraction = (1 - cos(pi * i / 64)) / 2
            y = height * (0.5 - min(0.99999, max(0.00001, fraction)))
            row = _wall_section(points, self.indices, y, directions)
            # Ignore hatches and isolated protrusions. Open sections and
            # strongly asymmetric bodies are poorly represented by circles.
            if row[11] <= 0:
                return None
            if row[-4] - row[3] > width * 0.075:
                irregular += 1
                if irregular > 12:
                    return None
            depths.append(round(height * fraction, 6))
            radii.append(min(width / 2, round(median(row), 6)))
        # Remove isolated ridges without changing monotone segments.
        radii[1:-1] = [median(triple) for triple in zip(radii, radii[1:], radii[2:])]
        # Classify the body independently of end flanges and booster nozzles.
        # The range across the body also detects symmetric curved tanks.
        body = radii[10:40] if booster else radii[10:-10]
        if max(body) - min(body) < width * 0.02:
            radius = median(body)
            if booster and radius < width * 0.475:
                return [(0.0, radius), (height, radius)]
            return None
        return _wall_knots(list(zip(depths, radii)), width * 0.0025)

    def write(self, destination: Path):
        vertex = Struct("<8fI")
        size = 16 + vertex.size * len(self.vertices) + 4 * (len(self.indices) + len(self.textures))
        if len(self.textures) > 255 or size > 16 << 20:
            raise ValueError("mesh exceeds AEM1 renderer limits")
        maps = [_texture(destination.parent, p) for p in self.textures]
        with destination.open("wb") as f:
            f.write(pack("<4sIII", b"AEM1", len(self.vertices), len(self.indices), len(maps)))
            for p, normal, uv, layer in self.vertices:
                position = (v - o for v, o in zip(p, self.center))
                f.write(vertex.pack(*position, *normal, *uv, layer))
            f.write(pack(f"<{len(self.indices)}I", *self.indices))
            f.write(pack(f"<{len(maps)}I", *maps))

    def append(self, node, pose, mu, resolve):
        normals, mirror = pose.normals()
        mesh = node.mesh
        if not mesh.normals:
            raise ValueError("missing mesh normals")
        for group, faces in enumerate(mesh.groups):
            material = node.materials[min(group, len(node.materials) - 1)]
            if material >= len(mu.materials):
                raise ValueError("unknown mesh material")
            slot, su, sv, du, dv = mu.materials[material] or (-1, 1, 1, 0, 0)
            layer = 0
            if slot >= 0:
                if slot >= len(mu.textures) or not mesh.uv:
                    raise ValueError("missing diffuse texture or UVs")
                path = resolve(mu.textures[slot])
                layer = self.textures.setdefault(path, len(self.textures) + 1)

            # At material boundaries a shared vertex needs distinct UVs/layers.
            remap = {}
            for a, b, c in faces:
                for i in ((a, c, b) if mirror else (a, b, c)):
                    if i not in remap:
                        position = pose.point(mesh.positions[i])
                        normal = _unit(_transform(normals, mesh.normals[i]))
                        u, v = mesh.uv[i] if mesh.uv else (0, 0)
                        uv = u * su + du, v * sv + dv
                        if not all(isfinite(t) and abs(t) < 10000 for t in position + uv):
                            raise ValueError("invalid mesh vertex")
                        remap[i] = len(self.vertices)
                        self.vertices.append((position, normal, uv, layer))
                    self.indices.append(remap[i])


def _basis(part, radial, jet):
    # Convert left-handed Unity coordinates to the game's right-handed frame.
    # Surface hardware points away from the attachment face along game +Z.
    if not radial:
        return ((1, 0, 0), (0, 1, 0), (0, 0, -1))
    values = part.get("node_attach", "0,0,0,1,0,0").split(",")
    x, y, z = _vector(",".join(values[3:6]))
    out = _unit((-x, -y, z))
    up = (0, 1, 0) if abs(out[1]) < 0.9 else (0, 0, 1)
    right = _unit(_cross(out, up))
    up = _cross(right, out)
    if jet:  # The jet mount in the craft already rotates local -Y outward.
        return right, tuple(-v for v in out), up
    return right, up, out


def _options(part):
    hidden, solar, albedo = set(), set(), None
    for module in part.nodes("MODULE"):
        name = module.get("name")
        if name == "ModuleParachute":
            hidden.add(module.get("canopyName", "canopy"))
        elif name == "ModuleJettison":
            hidden.add(module.get("jettisonName"))
        elif name == "ModuleDeployableSolarPanel":
            solar.add(module.get("animationName"))
        elif name == "ModulePartVariants" and module.get("baseVariant"):
            options = module.nodes("VARIANT")
            if not options:
                continue
            variant = options[base_variant_index(module)]
            for objects in variant.nodes("GAMEOBJECTS"):
                hidden.update(k for k, v in objects.values if v.lower() == "false")
            for mapping in variant.nodes("TEXTURE"):
                if not mapping.get("materialName") and not mapping.get("transformName"):
                    albedo = mapping.get("mainTextureURL")
    return hidden, solar, albedo


def read_model(game_data: Path, cfg: Path, part: Node, radial: bool = False) -> Model:
    model = Model()
    game_data = game_data.resolve()
    jet = part.get("category", "").lower() == "control" and any(
        m.get("name") == "ModuleRCSFX" for m in part.nodes("MODULE"))
    factor = float(part.get("rescaleFactor", "1.25"))
    if not 0 < factor < 1000:
        raise ValueError("invalid rescaleFactor")
    basis = Pose(tuple(tuple(v * factor for v in row) for row in _basis(part, radial, jet)))
    hidden, solar, albedo = _options(part)
    for block in part.nodes("MODEL") or [Node("legacy")]:
        if block.name == "legacy":
            base = cfg.resolve().parent / part.get("mesh", "model.mu")
            # Legacy mesh hints can be stale. The sole .mu in the folder is
            # unambiguous even if its spelling no longer matches the hint.
            choices = list(cfg.resolve().parent.glob("*.mu"))
            if len(choices) == 1:
                base = choices[0]
        else:
            base = game_data / block.get("model", "")
        path = _asset(game_data, base, (".mu",))
        mu = Mu(path.read_bytes(), deploy=solar)
        pose = basis.child(_vector(block.get("position", "0,0,0")),
                           _euler(block.get("rotation", "0,0,0")),
                           _vector(block.get("scale", "1,1,1")))
        replacements = {}
        for entry in part.all("texture") + block.all("texture"):
            slot, url = entry.split(",", 1)
            replacements[slot.strip().lower()] = game_data / url.strip()

        def resolve(texture):
            original = path.parent / texture
            file = game_data / albedo if albedo else replacements.get(original.stem.lower(), original)
            return _asset(game_data, file, (".dds", ".png", ".tga"))

        def visit(node, parent):
            if node.name in hidden:
                return
            # The root's translation is the PartTools authoring scene location.
            position = node.position if node is not mu.root else (0, 0, 0)
            frame = parent.child(position, _rotation(node.rotation), node.scale)
            if node.mesh and node.materials and node.tag != "Icon_Hidden":
                model.append(node, frame, mu, resolve)
            for child in node.children:
                visit(child, frame)

        visit(mu.root, pose)
    model.finish(part, radial, factor)
    return model
