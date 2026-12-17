"""Exercise the 0.8 BAT in an isolated directory without a playable executable."""

import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


@unittest.skipUnless(os.name == "nt", "requires Windows cmd and choice")
class LauncherTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="ham lite ")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.bat = "GTX1650-Lite-v08.bat"
        shutil.copyfile(Path(__file__).resolve().parents[2] / self.bat, self.root / self.bat)
        for file in ("vodka.exe", "D3D12/D3D12Core.dll", "fsr/amd_fidelityfx_loader_dx12.dll",
                     "fsr/amd_fidelityfx_upscaler_dx12.dll"):
            self.stub("target/ham8/" + file)
        for folder in ("ham6", "ham8/control", "ham8/sky", "ham8/nosky"):
            for name in ("2dc364df5d3278b8.compute.dxil", "940c2635dc1312f4.compute.dxil",
                         "example.interface"):
                self.stub(f"target/{folder}/ham-no-dxr/{name}")

    def stub(self, name):
        path = self.root / name
        path.parent.mkdir(exist_ok=True, parents=True)
        path.touch()
        return path

    def invoke(self, flag, key=b""):
        return subprocess.run(["cmd.exe", "/d", "/c", self.bat, flag], cwd=self.root,
                              input=key, capture_output=True, timeout=10)

    def test_modes(self):
        modes = [
            "sky sky 0.58 0 0.40 1 1",
            "control control 0.58 0 0.40 1 1",
            "performance sky 0.5 0 0.40 1 1",
            "nosky nosky 0.58 0 0.40 1 1",
            "diagnostic sky 0.58 1 0.40 1 1",
            "distance sky 0.58 0 0.50 1 1",
            "legacy sky 0.58 0 0.40 1 0",
        ]
        for index, expected in enumerate(modes, 1):
            with self.subTest(index=index):
                result = self.invoke("--preview", str(index).encode())
                self.assertEqual(result.returncode, 0, result.stdout)
                self.assertIn(expected.encode(), result.stdout)
                folder = expected.split()[1]
                self.assertIn(fr"target\ham8\{folder}\ham-no-dxr".encode(), result.stdout)

    def test_incomplete_shader_set(self):
        self.stub("target/ham6/ham-no-dxr/missing.compute.dxil")
        self.assertNotEqual(self.invoke("--preview", b"1").returncode, 0)

    def test_local_path(self):
        saved = self.root / ".ham-game.local.txt"
        for name, expected in [("missing.exe", 1), ("folder.exe", 1), ("text.txt", 1),
                               ("test & sample!.exe", 0)]:
            with self.subTest(name=name):
                if name == "folder.exe":
                    (self.root / name).mkdir()
                elif name != "missing.exe":
                    self.stub(name)
                saved.write_text(f'"{name}"\n')
                self.assertEqual(self.invoke("--check-path").returncode, expected)


if __name__ == "__main__":
    unittest.main()
