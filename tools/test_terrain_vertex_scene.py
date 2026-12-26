"""Exercise the shared terrain projection packet without a graphics device."""
import pathlib
import subprocess
import tempfile
import unittest


ROOT = pathlib.Path(__file__).resolve().parents[1]
SOURCE = r'''
#include <assert.h>
#include <math.h>
#include "terrain_maps.h"

static void close_to(float actual, float expected) {
    assert(fabsf(actual - expected) < 0.00001f);
}

static void check(float mode, int globe, float a, float b, float c, float d) {
    float scene[92], original[92], vertex[92];
    for (unsigned i = 0; i < 92; ++i) scene[i] = (float)i + 0.125f;
    scene[0] = 1000; scene[1] = 800; scene[2] = mode;
    scene[16] = 210; scene[17] = 510; scene[18] = 120;
    scene[32] = 630; scene[33] = 290; scene[34] = 400;
    if (globe) {
        scene[16] = 500; scene[17] = 400; scene[42] = -1;
    }
    memcpy(original, scene, sizeof scene);
    terrain_vertex_scene(vertex, scene);
    assert(memcmp(scene, original, sizeof scene) == 0);
    /* Fragment inputs, including ring/water fields, remain intact. */
    assert(memcmp(vertex, original, 88 * sizeof(float)) == 0);
    close_to(vertex[88], a); close_to(vertex[89], b);
    close_to(vertex[90], c); close_to(vertex[91], d);
}

static void biome(unsigned char *vertices, size_t patch, int16_t key) {
    memcpy(vertices + patch * 81 * 32 + 28, &key, sizeof key);
}

static void check_families(void) {
    /* Deliberately offset the packet to exercise unaligned input. */
    _Alignas(int16_t) unsigned char storage[3 * 81 * 32 + 1] = {0};
    unsigned char *vertices = storage + 1;
    assert(terrain_family(NULL, 0) == TerrainMixed);
    biome(vertices, 0, 0);
    biome(vertices, 1, 32767);
    assert(terrain_family(vertices, 2) == TerrainHome);
    biome(vertices, 1, -129);
    assert(terrain_family(vertices, 2) == TerrainMixed);
    biome(vertices, 0, -129);
    assert(terrain_family(vertices, 2) == TerrainLunar);
    biome(vertices, 2, -130);
    assert(terrain_family(vertices, 3) == TerrainMixed);
    biome(vertices, 0, -130);
    biome(vertices, 1, -259);
    assert(terrain_family(vertices, 3) == TerrainOther);
    biome(vertices, 2, -1);
    assert(terrain_family(vertices, 3) == TerrainMixed);
    biome(vertices, 0, -257);
    assert(terrain_family(vertices, 1) == TerrainMixed);
}

int main(void) {
    check_families();
    check(1, 0, 0.26f, 0.275f, 0.8f, 1.f); /* off-center flight */
    check(2, 0, -0.58f, -0.275f, 0.24f, 0.3f); /* chart lens */
    check(2, 1, 0.f, 0.f, 0.24f, 0.3f); /* isolated globe */
    return 0;
}
'''


class TerrainVertexScene(unittest.TestCase):
    def test_projection_packets(self):
        with tempfile.TemporaryDirectory() as directory:
            source = pathlib.Path(directory) / "test.c"
            binary = pathlib.Path(directory) / "test"
            source.write_text(SOURCE)
            subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror",
                            "-I", str(ROOT / "native"), str(source), "-o", str(binary)],
                           check=True)
            subprocess.run([str(binary)], check=True)


if __name__ == "__main__":
    unittest.main()
