"""Exercise an installed compiler and runtime on the actual native host."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
SUFFIX = ".exe" if os.name == "nt" else ""
ARCHIVE = "kakoi_runtime.lib" if os.name == "nt" else "libkakoi_runtime.a"


def run(*argv, cwd, env, expected=0):
    result = subprocess.run(argv, cwd=cwd, env=env, capture_output=True, timeout=90)
    assert result.returncode == expected, (argv, result.returncode, result.stdout, result.stderr)
    return result


def main():
    products = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="kakoi native ") as directory:
        place = Path(directory) / "インストール with spaces"
        binary = place / "bin"
        library = place / "lib" / "kakoi"
        binary.mkdir(parents=True)
        library.mkdir(parents=True)
        for name in ("kakoi", "kakoic"):
            shutil.copy2(products / (name + SUFFIX), binary)
        shutil.copy2(products / ARCHIVE, library)
        env = os.environ.copy()
        env.pop("KAKOI_RUNTIME", None)
        env.pop("KAKOI_TEST_RANKS", None)
        driver = binary / ("kakoi" + SUFFIX)
        compiler = binary / ("kakoic" + SUFFIX)
        src = place / "時計 with spaces.koi"
        src.write_bytes((ROOT / "examples" / "clock.koi").read_bytes())
        assert b"Native link check passed" in run(driver, "doctor", cwd=place, env=env).stdout
        assert run(driver, "check", src, cwd=place, env=env).returncode == 0
        assert run(driver, "run", src, "--interpret", cwd=place, env=env).stdout == b"Saku 0\n"
        assert run(driver, "run", src, cwd=place, env=env).stdout == b"Saku 0\n"
        run(driver, "build", src, cwd=place, env=env)
        output = src.with_suffix(SUFFIX)
        assert run(output, cwd=place, env=env).stdout == b"Saku 0\n"
        run(compiler, src, "--emit", "obj", cwd=place, env=env)
        assert src.with_suffix(".obj" if os.name == "nt" else ".o").is_file()

        draw = place / "選択 with spaces.koi"
        draw.write_text("fn main() { print(?bool); }\n", encoding="utf-8")
        for ranks, expected in (("0", b"false\n"), ("1", b"true\n")):
            env["KAKOI_TEST_RANKS"] = ranks
            assert run(driver, "run", draw, cwd=place, env=env).stdout == expected
            assert run(driver, "run", draw, "--interpret", cwd=place, env=env).stdout == expected
        env["KAKOI_TEST_RANKS"] = "invalid"
        assert run(driver, "run", draw, "--seed", "0", cwd=place, env=env).stdout == b"true\n"
        assert run(driver, "run", draw, "--seed", "0", "--interpret", cwd=place, env=env).stdout == b"true\n"
        env.pop("KAKOI_TEST_RANKS")
        assert run(driver, "run", draw, cwd=place, env=env).stdout in (b"true\n", b"false\n")

        original = src.read_bytes()
        run(driver, "build", src, "-o", src, cwd=place, env=env, expected=5)
        assert src.read_bytes() == original
        formatted = place / "整形 source.koi"
        formatted.write_text("fn main(){print(1);}\n", encoding="utf-8")
        run(driver, "fmt", formatted, cwd=place, env=env)
        assert formatted.read_text(encoding="utf-8") == "fn main() {\n    print(1);\n}\n"
        assert not list(place.rglob(".kakoi-*"))
    print("Installed native smoke passed")


if __name__ == "__main__":
    main()
