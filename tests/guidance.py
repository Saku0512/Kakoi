"""Exercise the installed diagnostic commands from outside the source tree."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest


JSON = "--diagnostic-format=json"
HINT = "  = ヒント: "
JAPANESE = r"[ぁ-んァ-ン一-龯]"

# Each program has one diagnostic. InternalError has no intentional source trigger.
SOURCES = {
    "InvalidEncoding": b"fn main(){\xff}",
    "InvalidToken": b"fn main(){\x1b}",
    "SyntaxError": b"fn main(){\r\n",
    "UnsupportedExtension": b"fn main(){print(odds{true});}",
    "DuplicateBinding": b"fn main(){let x=1;let x=2;}",
    "InvalidEntry": b"fn main(x:int){}",
    "UnknownType": b"type T=Absent;fn main(){}",
    "UnknownName": 'fn main(){\r\n\tprint("海",missing);\r\n}'.encode(),
    "DependencyCycle": b"type First=Second;type Second=First;fn main(){}",
    "InvalidDeclaration": b"type T=bool[1];fn main(){}",
    "WrongArity": b"fn main(){print(base());}",
    "NotMutable": b"fn main(){let x=1;x=2;}",
    "WrongType": b"fn main(){let flag:bool=1;}",
    "InvalidOperation": b"fn main(){print(true+1);}",
    "InvalidPolicy": b"type T=int=>wrap;fn main(){}",
    "ZeroDivisor": b"fn main(){print(1/0);}",
    "ConstraintViolation": b"fn main(){var hour:int[0..23]=24;}",
    "InvalidDomain": b"fn main(){print(?int);}",
    "MissingEvidence": b"fn main(){for(i in int[0..2]){let z:int[2]=?int[0..2]+i;}}",
    "UnsupportedCore": b"fn main(){for(i in bool){print(i);}}",
    "ResourceLimit": b"fn main(){print(" + b"!" * 100 + b"true);}",
}
OTHER_CODES = ("InternalError", "UsageError", "DriverError",
               "InvalidRank", "ChoiceExhausted", "ChoiceUnavailable")


class Guidance(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="kakoi guidance ")
        self.addCleanup(tmp.cleanup)
        self.src = Path(tmp.name) / "時計.koi"

    def cli(self, *args, status=0, tool="kakoi"):
        # No external helper or source checkout is needed for check or explain.
        result = subprocess.run([shutil.which(tool), *args], cwd=self.src.parent,
                                env={**os.environ, "PATH": "", "LC_ALL": "ja_JP.UTF-8"},
                                capture_output=True, timeout=10)
        self.assertEqual(result.returncode, status, (args, result.stderr))
        if status:
            self.assertEqual(result.stdout, b"")
            self.assertTrue(result.stderr)
            return result.stderr.decode()
        self.assertEqual(result.stderr, b"")
        return result.stdout.decode()

    def test_explain_examples_check(self):
        for code in (*SOURCES, *OTHER_CODES):
            with self.subTest(code=code):
                text = self.cli("explain", code)
                self.assertTrue(text.startswith(code), text)
                reason, label, example = text.partition("Example: ")
                self.assertTrue(label, text)
                self.assertNotRegex(reason, JAPANESE)
                self.assertRegex(reason[len(code):], r"[a-z]+ [a-z]+")
                source = example.rstrip("\n")
                self.assertNotIn("\n", source)
                self.src.write_text(source, encoding="utf-8")
                self.assertEqual(self.cli("check", self.src), "")
                self.src.unlink()
        self.assertEqual(list(self.src.parent.iterdir()), [])

    def test_explain_usage(self):
        for args in [(), ("",), ("unknownname",), ("UnknownCode",), ("--lang", "ja"),
                     ("UnknownName", "extra"), ("UnknownName", "--lang", "ja"), (b"\xff",)]:
            with self.subTest(args=args):
                self.cli("explain", *args, status=2)

    def test_localized_diagnostics(self):
        for code, source in SOURCES.items():
            with self.subTest(code=code):
                self.src.write_bytes(source)
                status = {"UnsupportedCore": 3, "UnsupportedExtension": 3,
                          "ResourceLimit": 4}.get(code, 1)
                default = self.cli("check", self.src, status=status)
                self.assertEqual(self.cli("check", "--lang", "en", self.src, status=status),
                                 default)
                raw = self.cli("check", self.src, JSON, status=status)
                self.assertEqual(self.cli("check", "--lang", "ja", self.src, JSON,
                                          status=status), raw)
                record = json.loads(raw)
                self.assertEqual(record["code"], code)
                en = default.splitlines()
                ja = self.cli("check", self.src, "--lang", "ja", status=status).splitlines()
                start, end = record["span"]["start"], record["span"]["end"]
                location = en[0].split(f": {code} [bytes ")[0]
                prefix = f"{location}: エラー {code} [バイト {start}..{end}]: "
                self.assertTrue(ja[0].startswith(prefix), ja[0])
                cause = ja[0][len(prefix):]
                self.assertRegex(cause, JAPANESE)
                self.assertNotIn(record["message"], cause)
                for detail in (record["evidence"] or {}).values():
                    self.assertIn(detail, cause)
                self.assertEqual(ja[1:3], en[1:3])
                self.assertEqual(len(ja), len(en) + 1)
                for note, translated in zip(en[3:], ja[3:-1]):
                    position, message = note.split(": ", 1)
                    self.assertTrue(translated.startswith(position + ": "), translated)
                    self.assertRegex(translated, JAPANESE)
                    self.assertNotIn(message, translated)
                self.assertTrue(ja[-1].startswith(HINT), ja)
                self.assertRegex(ja[-1][len(HINT):], JAPANESE)

    def test_unicode_location_and_ranked_evidence(self):
        self.src.write_bytes(SOURCES["UnknownName"])
        lines = self.cli("check", self.src, "--lang", "ja", status=1).splitlines()
        self.assertEqual(lines[:3], [
            f"{self.src}:2:14: エラー UnknownName [バイト 25..32]: 値「missing」が見つかりません。",
            '  |     print("海",missing);',
            "  |                ^^^^^^^",
        ])
        self.src.write_bytes(SOURCES["MissingEvidence"])
        lines = self.cli("check", self.src, "--lang", "ja", status=1).splitlines()
        self.assertEqual(len(lines[3:-1]), 3)
        for i, note in enumerate(lines[3:-1]):
            self.assertIn(f"[{i}]", note)
            if i:
                self.assertIn(f"int[{i}..{i+2}]", note)
                self.assertNotIn("requires", note)

    def test_phase_order_and_notes_before_hints(self):
        self.src.write_bytes(b"fn main(){print(1/0,unbound);let x=1;x=2;"
                             b"for(i in int[5..6]){for(j in int[1..2]){let y:int[0..6]=i+j;}}}")
        ja = self.cli("check", self.src, "--lang", "ja", status=1)
        codes = ["UnknownName", "NotMutable", "ZeroDivisor", "ConstraintViolation"]
        self.assertEqual(re.findall(r": エラー (\w+) ", ja), codes)
        self.assertEqual(ja.count(HINT), len(codes))
        self.assertIn("[0, 1]", ja.splitlines()[-2])
        self.assertTrue(ja.splitlines()[-1].startswith(HINT))
        raw = self.cli("check", self.src, JSON, status=1)
        self.assertEqual(self.cli(JSON, "check", self.src, "--lang", "ja", status=1), raw)
        self.assertEqual([json.loads(line)["code"] for line in raw.splitlines()], codes)

    def test_language_options(self):
        self.src.write_bytes(b"fn main(){}")
        for lang in ["ja", "en"]:
            self.assertEqual(self.cli("check", self.src, "--lang", lang), "")
            self.assertEqual(self.cli("check", JSON, "--lang", lang, self.src), "")
        for flags in [("--lang",), ("--lang", "fr"), ("--lang", b"\xff"), ("--lang=ja",),
                      ("--lang", "ja", "--lang", "ja"), ("--lang", "ja", "--lang", "en")]:
            with self.subTest(flags=flags):
                self.cli("check", self.src, *flags, status=2)
                result = self.cli("check", self.src, *flags, JSON, status=2)
                self.assertEqual(json.loads(result)["code"], "UsageError")
        for command in ["build", "run", "doctor"]:
            with self.subTest(command=command):
                args = [] if command == "doctor" else [self.src]
                self.cli(command, *args, "--lang", "ja", status=2)
        self.cli(self.src, "--lang", "ja", tool="kakoic", status=2)

    def test_help_io_and_json_precedence(self):
        help_text = self.cli("--help")
        self.assertIn("explain CODE", help_text)
        self.assertIn("--lang en|ja", help_text)
        self.assertNotIn("--lang", self.cli("--help", tool="kakoic"))
        for args in [("explain", "UnknownType", JSON), ("--lang", "ja", "check", self.src, JSON),
                     ("check", "--lang", JSON, self.src)]:
            with self.subTest(args=args):
                self.assertEqual(json.loads(self.cli(*args, status=2))["code"], "UsageError")
        self.assertIn("見つかりません", self.cli("check", "--lang", "ja", self.src, status=5))
        self.assertEqual(self.cli("check", self.src, JSON, status=5),
                         self.cli("check", self.src, JSON, "--lang", "ja", status=5))
        with open("/dev/full", "wb") as sink:
            result = subprocess.run(["kakoi", "explain", "UnknownType"], stdout=sink,
                                    stderr=subprocess.PIPE, timeout=10)
        self.assertEqual(result.returncode, 5)
        self.assertIn(b"Kakoi output error", result.stderr)

    def test_literals_and_file_names_are_data(self):
        source = 'fn main(){let s:string[prefix:"a, got b"]="c, got d";}'
        unusual = self.src.with_name("海\n時計.koi")
        unusual.write_text(source, encoding="utf-8")
        lines = self.cli("check", "--lang", "ja", unusual, status=1).splitlines()
        self.assertEqual(len(lines), 4)
        self.assertIn("海�時計.koi", lines[0])
        self.assertIn('string[prefix: "a, got b"]', lines[0])
        self.assertIn('"c, got d"', lines[0])
        self.assertEqual(lines[1], "  | " + source)

    def test_failed_redirect_preserves_primary_status(self):
        self.src.write_bytes(SOURCES["ResourceLimit"])
        with open("/dev/full", "wb") as sink:
            result = subprocess.run(["kakoi", "check", self.src, "--lang", "ja"],
                                    cwd=self.src.parent, stdout=subprocess.PIPE,
                                    stderr=sink, timeout=10)
        self.assertEqual((result.returncode, result.stdout), (4, b""))


if __name__ == "__main__":
    unittest.main()
