# Decorative storage-shell and fitting catalogue artwork

Original fictional display sculptures, not accurate hardware models. Art uses
only record names and broad civilian visual motifs, with intentionally invented
proportions, color bands and neutral blank ends. No real engineering dimensions,
specific mechanical systems, interior surfaces or functional construction are
represented. No runtime, manifest, simulation, selection or attachment changes.

- AEM1, one material/map ID 1, 512×512 opaque RGBA8, little endian.
- Y-up normalized art boxes: x/z radial extent ≤0.5, y in [0,1]; short
  forms intentionally do not fill unit height. Fit the actual bounds if
  displaying them in a detached artwork preview, not in selection/physics.
- Smooth analytic profile normals and independent flat decorative end normals,
  48 radial segments, duplicated periodic UV seams. Clear restrained ivory,
  graphite, brushed silver, ochre and copper palette. No photos, textures or
  marks borrowed from third parties. No functional interfaces. This group does
  not declare flush-seam metadata because the fictional proportions are
  independent aesthetic choices, not matching attachment interfaces.
- SIC (`18-sic`) and SIVB (`19-sivb`) should reuse `../SIC` and `../SIVB` from
  the previously approved stock artwork at the combined art base; only this
  lookup note, no duplicate binary or physical catalogue mapping.
- `25-dragon`, `25-ida2`, `37-surveyor`, `38-eagle` are in a separate group.

## Reproduction

`python3 content/art/catalogue/shells_generate.py --batch N` for N=1 through 5.
Use Python 3 with NumPy and Pillow (authored/tested at NumPy 2.3.5, Pillow
13.0.0). Add `--verify` to regenerate bytes in memory and check the AEM,
texture and neutral contact sheet exactly; also validates finite unit normals,
triangle winding, material/index bounds, UV seams, closed blank caps and
opaque image size. PNG outputs are offline static orthographic art previews
of the exact AEM bytes, not game captures. No live runtime activation asserted.

## Coverage and generation receipts

The table lists the SHA-256 of each one-model/one-map asset. Separate numbered
contact sheets contain all items in their generation batch.

| Batch | ID | Vertices | Triangles | AEM SHA-256 | RGBA SHA-256 |
|---:|---|---:|---:|---|---|
| 1 | `18-electron` | 1470 | 2688 | `ca35a24e2df9905dc2107dc422b9f2c9b2e016bda4ba63bb327b2fee8decfcf2` | `4ef9b8a785ac8bd36cf3c886023c4b6eec72a0d3085b47fd65a37c9d3d7d324a` |
| 1 | `18-electron-upper` | 1470 | 2688 | `8386edaf02face350726598386455332aa7502555b6c4942565562331e3c48b3` | `d465f7af82156b89a83062cfb598346db048d163368df337ddca18a4fe2a0550` |
| 1 | `18-falcon` | 1470 | 2688 | `4d6726dff014923f3d80139b20f7ee8f23b54bfa0410533d6af7be7c015efa0e` | `1e4d19fd4ce722023bac7de331ffc684444f733bb969b61623802aea3d2d2aad` |
| 1 | `18-falcon-upper` | 1470 | 2688 | `a22fb68e93a73bab0c93755d5c43dd7032ef0020e7a7fca0aa6463582ed1a08f` | `88a9db4be6cb14d9330152dcfcfda732422ea13f4534bd3882f12fbb68a22dae` |
| 1 | `19-sii` | 1421 | 2592 | `e28c232fece0c19a8ee8fa11b2bb33cb362c32ca386e264f0e65047ea0796e1e` | `ca1d9ba4221d53566ed53ffff69f40a098daab0d34f09604122e0c5a96afc739` |
| 1 | `19-centaur` | 1470 | 2688 | `c96a50cebbe4070bcb2af4d105833a85d02860acccd2c822341a0851651a3540` | `148caa3ce51eea828df00f1d7c8593e8f6484e5fce76a2c5c1772e828b3c92fc` |
