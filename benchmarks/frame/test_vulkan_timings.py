import unittest

from vulkan_timings import parse_timings


def log(msaa=4):
    return (f"SDL GPU driver: vulkan\nVulkan MSAA: {msaa}\n"
            "2 identical Vulkan replay frames\n"
            "replay_ns,0,10,20,35\nreplay_ns,1,0,0,0\n")


class VulkanTimingsTest(unittest.TestCase):
    def test_valid(self):
        for msaa in (1, 4):
            self.assertEqual(parse_timings(log(msaa), msaa, 2), [(0, 10, 20, 35), (1, 0, 0, 0)])

    def test_markers_and_failures(self):
        text = log()
        for bad in (
            text.replace("SDL GPU driver: vulkan", "SDL GPU driver: metal"),
            text + "SDL GPU driver: vulkan\n",
            text.replace("Vulkan MSAA: 4", "Vulkan MSAA: 1"),
            text.replace("2 identical", "3 identical"),
            text.replace("Vulkan replay frames", "Vulkan capture frames"),
            text + "2 identical Vulkan replay frames\n",
            text + "Validation Error: bad\n",
            text + "Assertion failure at file.c\n",
            text + "[mvk-error] failure\n",
        ):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                parse_timings(bad, 4, 2)
        for msaa, frames in ((2, 2), (4, 1), (4, 36001), (4, 3)):
            with self.subTest(msaa=msaa, frames=frames), self.assertRaises(ValueError):
                parse_timings(text, msaa, frames)

    def test_invalid_rows(self):
        text = log()
        for bad in (
            text.replace("replay_ns,1,0,0,0\n", ""),
            text.replace("replay_ns,1,", "replay_ns,0,"),
            text.replace("replay_ns,0,10", "replay_ns,1,10"),
            text.replace(",10,20,35", ",10,20,29"),
            text.replace(",10,20,35", ",-1,20,35"),
            text.replace(",10,20,35", ",nan,20,35"),
            text.replace(",10,20,35", ",10,20,35,1"),
            text + "replay_ns,2,1,2,3\n",
        ):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                parse_timings(bad, 4, 2)


if __name__ == "__main__":
    unittest.main()
