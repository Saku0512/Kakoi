"""Offline boundary tests. No remote, release, or tag is created."""
from io import BytesIO
import json
import os
import subprocess
import hashlib
import jsonschema
import re
from pathlib import Path
import tarfile
import tempfile
import tomllib
import unittest
from unittest.mock import patch
import sys

import compare
import differential

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import benchmark
import package
import release
import native_release as native
import native_dist as dist
import native_install
import windows_msi


class ReleaseIdentity(unittest.TestCase):
    def test_workspace_reports_the_v050_compiler_release(self):
        self.assertEqual(package.compiler_version(), "0.5.0")

    def test_release_evidence_documents_the_generated_proof_count(self):
        guide = (package.ROOT / "docs/release.md").read_text("utf-8")
        self.assertIn(f"compiles {len(compare.EXPANDED_NAMES)} Coq examples", guide)

    def test_readmes_link_published_and_development_distribution_guides(self):
        for name, development in (
            ("README.md", "current development installation guide"),
            ("README.ja.md", "現在の開発版の導入手順（英語）"),
        ):
            page = (package.ROOT / name).read_text("utf-8")
            self.assertIn("https://github.com/Saku0512/Kakoi/blob/v0.5.0/docs/native_distribution.md",
                          page)
            self.assertIn(f"[{development}](docs/native_distribution.md)", page)


class WindowsInstallerAuthoring(unittest.TestCase):
    def test_versioned_payload_and_per_user_upgrade(self):
        with tempfile.TemporaryDirectory() as root:
            payload = {}
            for filename in ("bin/kakoi.exe", "bin/kakoic.exe", "LICENSE", "NOTICES.md",
                             "manifest.json", "examples/clock.koi"):
                path = Path(root) / filename
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(filename)
                payload[filename] = path
            xml = windows_msi.wxs(payload, {"version": "0.3.0"})
            from xml.etree import ElementTree as ET
            base = "{" + windows_msi.XMLNS + "}"
            tree = ET.fromstring(xml)
            package = tree.find(base + "Package")
            self.assertEqual(package.attrib["Scope"], "perUser")
            self.assertEqual(package.attrib["Version"], "0.3.0")
            self.assertEqual(package.attrib["UpgradeCode"], windows_msi.UPGRADE_CODE)
            self.assertEqual(package.find(base + "MajorUpgrade").attrib["Schedule"],
                             "afterInstallInitialize")
            self.assertEqual(len(list(package.iter(base + "File"))), len(payload))
            self.assertEqual(len(set(node.attrib["Guid"] for node in package.iter(base + "Component"))),
                             len(payload) + 1)
            self.assertEqual(package.find(".//" + base + "Environment").attrib["Value"],
                             "[INSTALLFOLDER]bin")
            self.assertEqual(package.find(base + "Feature").attrib["ConfigurableDirectory"],
                             "INSTALLFOLDER")
            self.assertEqual(package.find(base + "Feature").attrib["AllowAbsent"], "no")
            self.assertEqual([feature.attrib["Title"] for feature in package.findall(base + "Feature")],
                             ["Kakoi", "Add Kakoi to user PATH"])
            self.assertEqual(package.find(base + "Feature[@Id='PathFeature']").attrib["Level"],
                             "1")
            with self.assertRaisesRegex(ValueError, "three-part"):
                windows_msi.wxs(payload, {"version": "0.3.0-dev"})
import sbom
from spdx_inventory import (CRATES_IO_SOURCE, SHIPPED_WORKSPACE, cargo_key,
                            check_cargo_graph, parse_cargo_tree, resolved_cargo_graph,
                            target_applies)
import provenance
import release_policy as policy
import walkthrough


def fixture_graph():
    rows = {(name, "0.1.0"): "MIT" for name in package.WORKSPACE}
    rows.update(sbom.notices("Cargo dependencies"))
    locked = {(p["name"], p["version"]): p["checksum"] for p in
              tomllib.loads((package.ROOT / "Cargo.lock").read_text())["package"] if "checksum" in p}
    selected = {f"{name}@{version}": {"name": name, "version": version,
                "license": license, "checksum": None if name in package.WORKSPACE else locked[(name, version)],
                "source": None if name in package.WORKSPACE else CRATES_IO_SOURCE}
                for (name, version), license in rows.items()}
    return selected, set(), set(selected)


def fixture_sbom(path, archive, version):
    def version_output(args, **kwargs):
        return "rustc 1.85.1" if args[0] == "rustc" else "1797990000"

    with patch.object(sbom, "cargo_graph", return_value=fixture_graph()), \
         patch.object(sbom.subprocess, "check_output", side_effect=version_output):
        sbom.write(path, archive, version)


def native_fixture_graph(version, target):
    roots = sorted(cargo_key(name, version) for name in dist.WORKSPACE)
    return {"target": target, "profile": "release", "roots": roots,
            "features": {key: [] for key in roots}, "edges": []}


def native_fixture_system():
    return {key: {"version": None, "evidence": "fixture: version not observed"}
            for key in ("llvm", "linker", "sdk", "runtime_libraries", "linkage")}


class SBOMGraph(unittest.TestCase):
    def test_all_seven_target_graphs_are_reachable_and_reviewed(self):
        for target in dist.SYSTEM:
            with self.subTest(target=target):
                rows, versions, graph = dist.cargo_inventory(target)
                self.assertEqual(versions, {package.compiler_version()})
                self.assertEqual(graph["target"], target)
                self.assertEqual(graph["profile"], "release")
                normal = check_cargo_graph(graph, rows,
                                           {(name, package.compiler_version()) for name in dist.WORKSPACE},
                                           target)
                self.assertTrue(normal)
                document = dist.sbom("kakoi-fixture", target, package.compiler_version(), "a" * 40,
                                     "1.85.1", b"archive", {"LICENSE": b"MIT"}, rows, graph)
                direct = [rel for rel in document["relationships"]
                          if rel["spdxElementId"] == "SPDXRef-Distribution"]
                self.assertFalse(any(rel["relatedSpdxElement"].startswith("SPDXRef-Cargo-")
                                     for rel in direct))
                self.assertEqual({rel["relatedSpdxElement"] for rel in direct
                                  if rel["relationshipType"] == "DEPENDS_ON"},
                                 {"SPDXRef-Workspace-" + name for name in SHIPPED_WORKSPACE})
                self.assertFalse(any(rel["relationshipType"] == "STATIC_LINK" and
                                     rel["relatedSpdxElement"].startswith("SPDXRef-Cargo-")
                                     for rel in document["relationships"]))
                for changed in (dict(rows[0], license="invalid"),
                                dict(rows[0], source_sha256="0" * 64),
                                dict(rows[0], copyright="invented")):
                    with self.assertRaisesRegex(ValueError, "unreviewed Cargo"):
                        dist.check_reviewed_cargo([changed])

    def test_filtered_resolution_tracks_features_and_build_transitives(self):
        roots = ["kakoi-cli", "kakoi-runtime"]
        names = roots + ["normal", "helper", "transitive", "platform-only", "dev-only"]
        packages = [{"id": name, "name": name,
                     "version": "0.5.0" if name in roots else "1.0.0"} for name in names]
        def dep(name, kind=None, target=None):
            return {"pkg": name, "dep_kinds": [{"kind": kind, "target": target}]}
        dual = {"pkg": "normal", "dep_kinds": [
            {"kind": None, "target": None},
            {"kind": "build", "target": "cfg(windows)"}]}
        nodes = [{"id": name, "deps": (
            [dual, dep("helper", "build"), dep("platform-only", target="cfg(windows)"),
             dep("dev-only", "dev")] if name == "kakoi-cli" else
            [dep("transitive")] if name == "helper" else [])} for name in names]
        metadata = {"packages": packages, "workspace_members": roots,
                    "resolve": {"nodes": nodes}}
        base = {("kakoi-cli", "0.5.0"), ("kakoi-runtime", "0.5.0"),
                ("normal", "1.0.0"), ("helper", "1.0.0"), ("transitive", "1.0.0")}
        for target, selected in (("x86_64-unknown-linux-gnu", base),
                                 ("x86_64-pc-windows-msvc", base | {("platform-only", "1.0.0")})):
            features = {key: ({"enabled"} if key[0] == "normal" and "windows" in target else set())
                        for key in selected}
            visible = {("kakoi-cli@0.5.0", "normal@1.0.0"),
                       ("kakoi-cli@0.5.0", "helper@1.0.0"),
                       ("helper@1.0.0", "transitive@1.0.0")}
            if "windows" in target:
                visible.add(("kakoi-cli@0.5.0", "platform-only@1.0.0"))
            cfg = {"windows"} if "windows" in target else {"unix", 'target_os="linux"'}
            graph = resolved_cargo_graph(metadata, selected, features, set(roots), target,
                                         visible, cfg)
            rows = [{"name": name, "version": "1.0.0",
                     "scope": "build-only" if name in ("helper", "transitive") else "normal"}
                    for name, version in sorted(selected) if name not in roots]
            check_cargo_graph(graph, rows, {(name, "0.5.0") for name in roots}, target)
            self.assertNotIn("dev-only@1.0.0", graph["features"])
            self.assertEqual(graph["features"]["normal@1.0.0"],
                             ["enabled"] if "windows" in target else [])
            self.assertIn({"from": "helper@1.0.0", "to": "transitive@1.0.0", "kind": "normal"},
                          graph["edges"])
            self.assertEqual(
                {edge["kind"] for edge in graph["edges"] if
                 edge["from"] == "kakoi-cli@0.5.0" and edge["to"] == "normal@1.0.0"},
                {"normal", "build"} if "windows" in target else {"normal"})

    def test_target_cfg_and_tree_direct_edges(self):
        cfg = {"unix", 'target_os="linux"', 'target_arch="x86_64"'}
        self.assertTrue(target_applies('cfg(all(unix, target_os = "linux"))',
                                       "x86_64-unknown-linux-gnu", cfg))
        self.assertTrue(target_applies('cfg(any(windows, not(target_arch = "aarch64")))',
                                       "x86_64-unknown-linux-gnu", cfg))
        self.assertFalse(target_applies("cfg(windows)", "x86_64-unknown-linux-gnu", cfg))
        self.assertFalse(target_applies("x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu", cfg))
        with self.assertRaisesRegex(ValueError, "invalid Cargo target selector"):
            target_applies("cfg(any(windows", "x86_64-unknown-linux-gnu", cfg)
        active, features, pairs = parse_cargo_tree(
            "0root v1.0.0|MIT|default\n1child v2.0.0|MIT|\n"
            "2leaf v3.0.0|Apache-2.0|std\n\n0other v1.0.0|MIT|\n")
        self.assertEqual(len(active), 4)
        self.assertEqual(features[("root", "1.0.0")], {"default"})
        self.assertEqual(pairs, {("root@1.0.0", "child@2.0.0"),
                                 ("child@2.0.0", "leaf@3.0.0")})

    def test_metadata_uses_selected_lockfile_checksums(self):
        listed = sbom.notices("Cargo dependencies")
        locked = {(p["name"], p["version"]): p for p in
                  tomllib.loads((package.ROOT / "Cargo.lock").read_text())["package"]}
        version = tomllib.loads((package.ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
        packages = []
        for (name, version), license in sorted({**listed, **{
                (name, version): "MIT" for name in package.WORKSPACE}}.items()):
            packages.append({"id": f"{name}@{version}", "name": name, "version": version,
                             "license": license, "source": locked[(name, version)].get("source")})
        members = [p["id"] for p in packages if p["name"] in package.WORKSPACE]
        root = next(p["id"] for p in packages if p["name"] == "kakoi-cli")
        nodes = [{"id": p["id"], "deps": ([{"pkg": q["id"], "dep_kinds": [
            {"kind": "build" if q["name"] == "autocfg" else None}]} for q in packages
            if q["name"] not in package.WORKSPACE] if p["id"] == root else [])}
            for p in packages]
        metadata = {"packages": packages, "workspace_members": members, "resolve": {"nodes": nodes}}
        tree = "\n".join(f'{p["name"]} v{p["version"]}|{p["license"]}' for p in packages)
        depth_tree = (f'0kakoi-cli v{package.compiler_version()}|MIT|\n' +
                      "\n".join(f'1{p["name"]} v{p["version"]}|{p["license"]}|'
                                for p in packages if p["name"] not in package.WORKSPACE) +
                      "\n\n" + "\n\n".join(
                          f'0{p["name"]} v{p["version"]}|{p["license"]}|'
                          for p in packages if p["name"] in package.WORKSPACE and
                          p["name"] != "kakoi-cli"))

        def output(args, **_):
            if args[:2] == ["cargo", "tree"]:
                if "depth" in args:
                    return depth_tree
                return tree.replace("\n", "|\n") + "|" if "{p}|{l}|{f}" in args else tree
            if args[:3] == ["rustc", "--print", "cfg"]:
                return "unix\ntarget_os=\"linux\"\n"
            self.assertIn("--filter-platform", args)
            return json.dumps(metadata).encode()

        with patch.object(package, "verify_cargo_notices"), \
             patch.object(sbom.subprocess, "check_output", side_effect=output):
            selected, edges, normal = sbom.cargo_graph()
        self.assertEqual(set(selected), {p["id"] for p in packages})
        self.assertEqual(len(edges), len(listed))
        self.assertNotIn("autocfg@1.5.2", normal)
        for (name, version) in listed:
            self.assertEqual(selected[f"{name}@{version}"]["checksum"],
                             locked[(name, version)]["checksum"])
        with patch.object(dist.subprocess, "check_output", side_effect=output):
            native_rows, _, native_graph = dist.cargo_inventory(package.TARGET)
        self.assertEqual({(row["name"], row["version"]) for row in native_rows}, set(listed))
        self.assertEqual(native_graph["profile"], "release")

        foreign = next(p for p in packages if p["name"] not in package.WORKSPACE)
        foreign["source"] = "registry+https://registry.example.invalid/index"
        lock_data = tomllib.loads((package.ROOT / "Cargo.lock").read_text())
        next(p for p in lock_data["package"] if (p["name"], p["version"]) ==
             (foreign["name"], foreign["version"]))["source"] = foreign["source"]
        with patch.object(package, "verify_cargo_notices"), \
             patch.object(sbom.tomllib, "loads", return_value=lock_data), \
             patch.object(sbom.subprocess, "check_output", side_effect=output):
            for builder in (sbom.cargo_graph, lambda: dist.cargo_inventory(package.TARGET)):
                with self.assertRaisesRegex(ValueError, "unsupported Cargo registry"):
                    builder()


class Comparison(unittest.TestCase):
    def test_v050_shared_judgments_and_boundaries(self):
        self.assertEqual(set(compare.V050_NAMES), {
            "v050-set", "v050-draw", "v050-odds",
            "v050-random-replacement", "v050-family-route",
            "v050-optimized-pure", "v050-optimized-draw",
        })
        self.assertEqual({row.name for row in compare.V050_BOUNDARIES},
                         {"v050-transition-cycle", "v050-origin-code"})
        expected = compare.expected_report()["cases"]
        self.assertEqual(expected["v050-transition-cycle"]["comparison"], "verdict")
        self.assertEqual(expected["v050-origin-code"]["comparison"], "code")

    def test_v040_shared_judgments_cover_every_completed_workstream(self):
        expected = {
            "v040-width-boundary", "v040-width-overflow",
            "v040-rational-arithmetic", "v040-rational-zero-divisor",
            "v040-float-arithmetic", "v040-float-invalid-conversion",
            "v040-open-stride", "v040-stride-gap",
            "v040-directional-policy", "v040-invalid-correction",
            "v040-array-access", "v040-array-bounds",
            "v040-array-constraints", "v040-array-duplicate",
            "v040-composite-update", "v040-composite-atomic-rejection",
        }
        self.assertEqual(set(compare.V040_NAMES), expected)
        self.assertLessEqual(expected, {row.name for row in compare.expanded_inventory()})

    def test_v040_differential_inventory_keeps_release_and_atomic_failure_cases(self):
        self.assertEqual(set(differential.V040_ACCEPTED), {
            "prorated-charge.koi", "booking-batch.koi",
        })
        self.assertIn("booking-batch-invariant.koi", differential.V040_REJECTED)
        self.assertEqual(differential.V040_REJECTED["booking-batch-invariant.koi"],
                         "ConstraintViolation")

    def test_byte_transport_and_result_framing(self):
        rows = compare.inventory()
        self.assertTrue({"clock", "strict-write", "nominal", "scalar-length", "depth-limit",
                         "reservation-valid", "reservation-reversed", "reservation-name",
                         "reservation-swapped-ids"}
                        <= {r.name for r in rows})
        self.assertEqual({case.name for case in compare.expanded_inventory()},
                         set(compare.EXPANDED_NAMES))
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "Cases.v"
            compare.generate(rows, path)
            data = re.findall(r"map ascii_of_nat \[([^]]*)\]", path.read_text())
            self.assertEqual([bytes(map(int, block.split(";"))) for block in data],
                             [r.source for r in rows])
            obligations = Path(directory) / "Obligations.v"
            compare.generate_obligations(rows, obligations)
            proof = obligations.read_text("ascii")
            self.assertEqual(proof.count("Proof. vm_compute. reflexivity. Qed."),
                             len(compare.EXPANDED_NAMES))
            for row in compare.expanded_inventory():
                self.assertIn("expanded_" + row.name.replace("-", "_"), proof)
        accepted = '= "0:accept" : string'
        self.assertEqual(compare.parse_coq(accepted, rows[:1]), [compare.record("accept")])
        for result in ["", accepted, accepted + "\n" + accepted, '= "1:accept" : string',
                       '= "0:WrongType [3,2)" : string', '= "0:InvalidToken [1,500)" : string',
                       accepted + " junk", '= "0:unexpected-fragment" : string']:
            with self.subTest(result=result), self.assertRaises(ValueError):
                compare.parse_coq(result, rows[:2] if result in (accepted, accepted + "\n" + accepted) else rows[:1])

    def test_function_modes_and_proof_boundary(self):
        data = compare.expected_report()
        cases = data["cases"]
        declaration, executable = cases["fn-declarations"], cases["fn-missing-main"]
        self.assertEqual(declaration["bytes_hex"], executable["bytes_hex"])
        self.assertEqual((declaration["mode"], declaration["coq"][0]), ("fragment", "accept"))
        self.assertEqual((executable["mode"], executable["coq"][1]), ("executable", "InvalidEntry"))
        self.assertTrue(set(data["execution_only"]).isdisjoint(cases))
        self.assertIn("fn-ranks", data["execution_only"])
        for field in ("unproved", "execution_only"):
            with self.assertRaises(ValueError):
                compare.verify_report({**data, field: []})
        declaration["mode"] = "executable"
        with self.assertRaises(ValueError):
            compare.verify_report(data)

    def test_categories_are_disjoint(self):
        ref = compare.record("reject", "WrongType", 2, 3)
        for verdict, expected in [
            (ref, "match"), (compare.record("accept"), "verdict"),
            (compare.record("reject", "WrongType", 3, 4), "span"),
            (compare.record("reject", "InvalidOperation", 3, 4), "code"),
            (compare.record("unsupported"), "unsupported"), (compare.record("limit"), "limit"),
        ]:
            self.assertEqual(compare.classify(ref, verdict), expected)

    def test_benchmark_checks_each_expected_output(self):
        expected = {name: output for name, _, output in benchmark.inputs()}
        self.assertEqual(set(expected), {"clock", "integer", "straight", "Unicode", "sum", "functions"})
        self.assertEqual(expected["sum"], b"8385\n")
        self.assertEqual(expected["functions"], b"120 23 7 42\n")
        with self.assertRaises(RuntimeError):
            benchmark.checked([sys.executable, "-c", "print(1)"], b"2\n")


    def test_matching_cases_cannot_disappear_or_change_silently(self):
        rows = compare.inventory()
        with patch.object(compare, "CASES", [c for c in compare.CASES if c.name != "scalar-length"]):
            with self.assertRaises(ValueError):
                compare.inventory()
        from dataclasses import replace
        changed = [replace(c, source=c.source + b" ") if c.name == "nominal" else c
                   for c in compare.CASES]
        with patch.object(compare, "CASES", changed), self.assertRaises(ValueError):
            compare.inventory()
        with patch.object(compare, "DIAGNOSTIC_CASES", compare.DIAGNOSTIC_CASES[:-1]), self.assertRaises(ValueError):
            compare.inventory()
        self.assertEqual(rows, compare.inventory())

    def test_comparable_differences_cannot_be_allowlisted(self):
        original = json.loads(compare.BASELINE.read_text("utf-8"))
        row = next(r for r in compare.inventory() if r.name == "unknown-type")
        expected = compare.expected_report()["cases"][row.name]["rust"]
        with tempfile.TemporaryDirectory() as tmp:
            baseline = Path(tmp) / "differences.json"
            for stale in (["reject", "InvalidDeclaration", 26, 26],
                          ["reject", "UnknownType", 7, 8], ["unsupported", "UnsupportedCore", 7, 14]):
                original["differences"][row.name] = [
                    row.clause, hashlib.sha256(row.source).hexdigest(), expected, stale]
                baseline.write_text(json.dumps(original))
                with patch.object(compare, "BASELINE", baseline), self.assertRaisesRegex(
                        ValueError, "invalid baseline difference"):
                    compare.expected_report()

    def test_report_preserves_differences_and_their_expected_diagnostics(self):
        for field in ("missing", "span", "code", "counts", "secondary", "verdict"):
            data = compare.expected_report()
            cases = data["cases"]
            if field == "missing":
                del cases["clock"]
            elif field == "span":
                cases["strict-write"]["coq"] = ["reject", "ConstraintViolation", 0, 1]
            elif field == "code":
                cases["unknown-type"]["coq"] = ["reject", "InvalidDeclaration", 26, 26]
            elif field == "counts":
                data["counts"]["match"] += 1
            elif field == "secondary":
                cases["phase-order"]["rust_diagnostics"] = cases["phase-order"]["rust_diagnostics"][:1]
            else:
                cases["clock"]["coq"] = ["reject", "WrongType", 0, 1]
            with self.subTest(field=field), self.assertRaises(ValueError):
                compare.verify_report(data)

    def test_rss_samples_must_be_fresh(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(benchmark, "checked", return_value=1):
            work = Path(tmp)
            (work / "rss").write_text("123")
            with self.assertRaises((FileNotFoundError, ValueError)):
                benchmark.measure(["unused"], b"", 1, work)

    def test_comparison_never_overwrites_a_report(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "result.json"
            path.write_bytes(b"previous")
            with self.assertRaises(FileExistsError):
                compare.write_report(path, {})
            result = subprocess.run(["sh", "proofs/check.sh", "--compare", path],
                                    cwd=compare.ROOT, capture_output=True, timeout=5)
            self.assertEqual(result.returncode, 2)
            self.assertEqual(path.read_bytes(), b"previous")


class Packaging(unittest.TestCase):
    def test_release_scenarios_ship_in_every_distribution(self):
        examples = {
            "examples/reservation.koi",
            "examples/prorated-charge.koi",
            "examples/booking-batch.koi",
            "examples/rejected/reservation-reversed.koi",
            "examples/rejected/reservation-empty.koi",
            "examples/rejected/reservation-name.koi",
            "examples/rejected/reservation-swapped-ids.koi",
            "examples/rejected/prorated-charge-zero-divisor.koi",
            "examples/rejected/prorated-charge-overflow.koi",
            "examples/rejected/prorated-charge-invalid-correction.koi",
            "examples/rejected/booking-batch-duplicate.koi",
            "examples/rejected/booking-batch-unsorted.koi",
            "examples/rejected/booking-batch-index.koi",
            "examples/rejected/booking-batch-invariant.koi",
        }
        self.assertLessEqual(examples, set(package.GUIDE_FILES))
        self.assertLessEqual(examples, set(native_install.EXAMPLES))
        installer = (package.ROOT / "site/install.sh").read_text("utf-8")
        for name in examples:
            self.assertIn(name, installer)
        attributes = (package.ROOT / ".gitattributes").read_text("utf-8").splitlines()
        self.assertIn("*.koi text eol=lf", attributes)

    def test_bilingual_walkthrough(self):
        for name in ("README.md", "README.ja.md"):
            page = (package.ROOT / name).read_text("utf-8")
            for link in (*walkthrough.GUIDES, walkthrough.MATRIX):
                self.assertIn(f"]({link})", page)
        env = os.environ.copy()
        env.pop("KAKOI_TEST_RANKS", None)
        env.pop("KAKOI_RUNTIME", None)
        walkthrough.verify(package.ROOT, env)

    def test_guides_detect_drift_before_running(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in walkthrough.FILES:
                target = root / name
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes((package.ROOT / name).read_bytes())
            page = root / "docs/guide.ja.md"
            original = page.read_text("utf-8")
            for old, new, reason in [
                    ("bonus 4 10 7", "bonus 4 10 8", "translations disagree"),
                    ("../examples/die.koi", "../examples/none.koi", "missing links"),
                    ("```console", "```text", "incomplete walkthrough")]:
                page.write_text(original.replace(old, new), encoding="utf-8")
                with self.subTest(old=old), self.assertRaisesRegex(ValueError, reason):
                    list(walkthrough.transcripts(root))
            english = root / "docs/guide.md"
            en = english.read_text("utf-8")
            for path, content in ((page, original), (english, en)):
                path.write_text(content.replace("Saku 0", "Saku 1"), encoding="utf-8")
            # The same wrong output in both languages must still fail.
            with self.assertRaisesRegex(ValueError, "walkthrough mismatch"):
                walkthrough.verify(root, os.environ)
            english.write_text(en, encoding="utf-8")
            page.write_text(original, encoding="utf-8")
            (root / "examples/guard.koi").unlink()
            with self.assertRaisesRegex(ValueError, "broken local link"):
                list(walkthrough.transcripts(root))

    def test_workspace_licenses_and_linux_notices(self):
        package.verify_notices(package.ROOT, package.ROOT)
        text = (package.ROOT / "THIRD_PARTY_NOTICES.md").read_text("utf-8")
        package.verify_cargo_notices(text)
        with self.assertRaisesRegex(ValueError, "review Cargo notices"):
            package.verify_cargo_notices(text.replace("| `autocfg`", "| `other`"))

    def test_packagers_use_the_same_workspace_inventory(self):
        self.assertEqual(package.WORKSPACE, dist.WORKSPACE)

    def test_reviewed_notices_survive_packaging(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in package.NOTICES:
                (root / name).write_bytes((package.ROOT / name).read_bytes())
            package.verify_notices(root, root)
            for name, removed in [
                ("LICENSE", "The above copyright notice and this permission notice"),
                ("THIRD_PARTY_NOTICES.md", "Copyright (c) 2018 Josh Stone"),
                ("THIRD_PARTY_NOTICES.md", "| `addr2line`"),
                ("THIRD_PARTY_NOTICES.md", "UNICODE LICENSE V3"),
            ]:
                with self.subTest(removed=removed):
                    source = root / name
                    data = source.read_bytes()
                    self.assertIn(removed.encode(), data)
                    # Even a byte-for-byte copy of a damaged checkout must fail.
                    source.write_bytes(data.replace(removed.encode(), b""))
                    with self.assertRaisesRegex(ValueError, "unreviewed notice"):
                        package.verify_notices(root, root)
                    source.write_bytes(data)

    def test_documented_install_stops_on_failure(self):
        guide = (package.ROOT / "docs/install.md").read_text("utf-8")
        self.assertIn("```text\n" + package.BATTLE_OUTPUT.decode("ascii") + "```", guide)
        commands, = [s for s in re.findall(r"^```sh\n(.*?)^```$", guide, re.M | re.S)
                     if "sha256sum" in s]
        version = package.compiler_version()
        self.assertEqual(re.findall(r"^version=(\S+)$", commands, re.M), [version])
        name = package.basename(version)
        with tempfile.TemporaryDirectory(prefix="Kakoi install ") as tmp:
            root = Path(tmp)
            prefix = root / ".local/opt" / name
            archive = root / (name + ".tar.gz")
            sidecar = archive.with_suffix(".sha256")
            log = root / "runs"
            driver = b'#!/bin/sh\nprintf "%s\\n" "$#" "$@" >> "$HOME/runs"\nexit "$STATUS"\n'
            with tarfile.open(archive, "w:gz") as tar:
                entry = tarfile.TarInfo(name + "/bin/kakoi")
                entry.size, entry.mode = len(driver), 0o755
                tar.addfile(entry, BytesIO(driver))

            def install(status=0):
                return subprocess.run(["sh", "-c", commands], cwd=root, capture_output=True,
                                      env=dict(HOME=tmp, PATH="/usr/bin:/bin", STATUS=str(status)),
                                      timeout=20).returncode

            # A checksum for another file can pass sha256sum -c on its own.
            other = root / "other"
            other.write_bytes(b"other")
            for invalid in ("0" * 64 + "  " + archive.name + "\n", package.checksum(other)):
                sidecar.write_text(invalid)
                self.assertNotEqual(install(), 0)
                self.assertFalse(prefix.exists())
                self.assertFalse(log.exists())
            sidecar.write_text(package.checksum(archive))
            self.assertEqual(install(), 0)
            self.assertEqual(log.read_text().splitlines(), [
                "1", "doctor",
                "2", "run", str(prefix / "examples/clock.koi"),
                "5", "run", str(prefix / "examples/battle.koi"), "--seed", "2026", "-O2",
            ])
            log.unlink()
            self.assertNotEqual(install(), 0)
            self.assertFalse(log.exists())
            prefix.rename(root / "previous")
            self.assertNotEqual(install(1), 0)
            self.assertEqual(log.read_text().splitlines(), ["1", "doctor"])

    def test_archive_requires_notices_and_examples(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for missing in sorted(package.NOTICES | set(package.GUIDE_FILES)):
                path = root / (Path(missing).name + ".tar.gz")
                with tarfile.open(path, "w:gz") as tar:
                    for name in sorted(package.REQUIRED - {missing}):
                        entry = tarfile.TarInfo(package.basename("0.1.0") + "/" + name)
                        entry.mode = 0o755 if name in package.BIN else 0o644
                        entry.size = 1
                        tar.addfile(entry, BytesIO(b"x"))
                with self.assertRaisesRegex(ValueError, "missing archive.*" + re.escape(missing)):
                    package.unpack(path, "0.1.0", root / ("out-" + missing))

    def test_stale_host_output_is_never_installed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            target = root / "custom target"
            prefix = root / "prefix"
            tools = root / "tools"
            tools.mkdir()
            # A configured target moves Cargo's products into a triple subdirectory.
            for subdir, data in [("release", b"stale"), (package.TARGET + "/release", b"current")]:
                dest = target / subdir
                dest.mkdir(parents=True)
                for name in ("kakoi", "kakoic", "libkakoi_runtime.a"):
                    (dest / name).write_bytes(data)
            cargo = tools / "cargo"
            cargo.write_text('#!/bin/sh\nexit 0\n')
            cargo.chmod(0o755)
            env = dict(os.environ, PATH=str(tools) + ":" + os.environ["PATH"],
                       PREFIX=str(prefix), CARGO_BUILD_TARGET=package.TARGET, CARGO_TARGET_DIR=str(target))
            subprocess.run(["sh", "scripts/install.sh"], cwd=package.ROOT, env=env, check=True)
            for name in package.BIN | {package.RUNTIME}:
                self.assertEqual((prefix / name).read_bytes(), b"current")

    def test_failed_smoke_does_not_publish_or_block_retry(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            installed, out = root / "installed", root / "out"
            for name in package.BIN | {package.RUNTIME}:
                path = installed / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"build")
            with patch.object(package, "compiler_version", return_value="0.1.0"), \
                 patch.object(package, "verify_cargo_notices"), \
                 patch.object(package, "smoke", side_effect=RuntimeError("failed")):
                with self.assertRaises(RuntimeError):
                    package.package(out, installed)
            self.assertEqual(list(out.iterdir()), [])
            with patch.object(package, "compiler_version", return_value="0.1.0"), \
                 patch.object(package, "verify_cargo_notices"), \
                 patch.object(package, "smoke"), \
                 patch.object(sbom, "cargo_graph", return_value=fixture_graph()), \
                 patch.object(sbom.subprocess, "check_output",
                              side_effect=lambda args, **kwargs:
                              "rustc 1.85.1" if args[0] == "rustc" else "1797990000"):
                package.package(out, installed)
                original = {p.name: p.read_bytes() for p in out.iterdir()}
                self.assertEqual(len(original), 3)
                with self.assertRaises(FileExistsError):
                    package.package(out, installed)
                self.assertEqual(original, {p.name: p.read_bytes() for p in out.iterdir()})


class ReleaseControls(unittest.TestCase):
    def setUp(self):
        self.state = {"rulesets?per_page=100": [],
                      "environments?per_page=100": dict(total_count=0, environments=[]),
                      "": {"owner": dict(type="User", login="Saku0512", id=1)}}
        self.changes = []

    def create(self, path, method, body):
        from copy import deepcopy
        data = deepcopy(body)
        self.changes.append((path, method))
        if path == "rulesets":
            listing = self.state["rulesets?per_page=100"]
            listing.append({"id": len(listing) + 1})
            self.state[f"rulesets/{len(listing)}"] = data
        elif path == policy.ENV:
            self.assertEqual(data["reviewers"], [{"type": "User", "id": 1}])
            self.state["environments?per_page=100"] = dict(
                total_count=1, environments=[dict(name="compiler-release")])
            self.state[path] = dict(can_admins_bypass=data["can_admins_bypass"],
                                    deployment_branch_policy=data["deployment_branch_policy"],
                                    protection_rules=[dict(type="required_reviewers",
                                        prevent_self_review=data["prevent_self_review"], reviewers=[
                                        dict(type="User", reviewer=dict(login="Saku0512"))])])
            self.state[policy.POLICIES] = dict(total_count=0, branch_policies=[])
        elif path == policy.POLICIES:
            self.state[path] = dict(total_count=1, branch_policies=[data])
        else:
            self.fail(path)

    def test_release_controls_are_explicit_and_idempotent(self):
        with self.assertRaisesRegex(ValueError, "missing release controls"):
            policy.inspect(self.state.__getitem__)
        self.assertFalse(self.changes)
        policy.inspect(self.state.__getitem__, self.create)
        policy.inspect(self.state.__getitem__)
        policy.inspect(self.state.__getitem__, self.create)
        self.assertEqual(self.changes, [("rulesets", "POST")] * 3 + [
            (policy.ENV, "PUT"), (policy.POLICIES, "POST")])

    def test_release_branch_is_separately_required_and_provisioned(self):
        policy.inspect(self.state.__getitem__, self.create)
        self.state["rulesets?per_page=100"].pop()
        self.changes.clear()
        with self.assertRaisesRegex(ValueError, "Kakoi release branches"):
            policy.inspect(self.state.__getitem__)
        policy.inspect(self.state.__getitem__, self.create)
        self.assertEqual(self.changes, [("rulesets", "POST")])
        release = self.state["rulesets/3"]
        self.assertEqual(release["conditions"]["ref_name"],
                         dict(include=["refs/heads/release/v*"], exclude=[]))
        self.assertEqual(release["rules"], self.state["rulesets/1"]["rules"])
        self.assertEqual(release["rules"][-1]["parameters"]["required_status_checks"],
                         [dict(context=name, integration_id=15368) for name in ("linux", "verify")])

    def test_branch_checks_require_actions_and_single_owner_workflow(self):
        from copy import deepcopy
        policy.inspect(self.state.__getitem__, self.create)
        self.changes.clear()
        for branch in ("rulesets/1", "rulesets/3"):
            for key, wrong in [
                ("required_approving_review_count", 1), ("require_code_owner_review", True),
                ("require_last_push_approval", True), ("required_review_thread_resolution", False),
                ("required_reviewers", [{"type": "Team"}]),
                ("require_extra_approval_for_unattributed_changes", True),
                ("strict_required_status_checks_policy", False),
                ("integration_id", -1), ("integration_id", 99999),
            ]:
                for value in (None, wrong):
                    state = deepcopy(self.state)
                    review, checks = [rule["parameters"] for rule in state[branch]["rules"][-2:]]
                    target = (checks["required_status_checks"][0] if key == "integration_id"
                              else checks if key in checks else review)
                    if value is None:
                        if key not in target:
                            continue
                        del target[key]
                    else:
                        target[key] = value
                    with self.subTest(branch=branch, key=key, value=value), self.assertRaises(ValueError):
                        policy.inspect(state.__getitem__, self.create)
        self.assertFalse(self.changes)

    def test_missing_controls_do_not_trigger_writes_before_conflict_detection(self):
        policy.inspect(self.state.__getitem__, self.create)
        self.state["rulesets?per_page=100"].pop()
        self.state[policy.ENV]["can_admins_bypass"] = True
        self.changes.clear()
        with self.assertRaises(ValueError):
            policy.inspect(self.state.__getitem__, self.create)
        self.assertFalse(self.changes)

    def test_never_relax_conflicting_controls(self):
        from copy import deepcopy
        policy.inspect(self.state.__getitem__, self.create)
        self.changes.clear()
        for name, edit in [
            ("release disabled", lambda s: s["rulesets/3"].update(enforcement="disabled")),
            ("release pattern", lambda s: s["rulesets/3"]["conditions"]["ref_name"].update(
                include=["refs/heads/release/v0.1.0"])),
            ("release bypass", lambda s: s["rulesets/3"].update(bypass_actors=[{}])),
            ("admin bypass", lambda s: s[policy.ENV].update(can_admins_bypass=True)),
            ("unknown admin bypass", lambda s: s[policy.ENV].pop("can_admins_bypass")),
            ("prevent self review", lambda s: s[policy.ENV]["protection_rules"][0].update(
                prevent_self_review=True)),
            ("unknown self review", lambda s: s[policy.ENV]["protection_rules"][0].pop("prevent_self_review")),
            ("unknown ref type", lambda s: s[policy.POLICIES]["branch_policies"][0].pop("type")),
            ("branch", lambda s: s["rulesets/1"].update(enforcement="disabled")),
            ("status", lambda s: s["rulesets/1"]["rules"][-1]["parameters"]["required_status_checks"].pop()),
            ("unresolved", lambda s: s["rulesets/1"]["rules"][-2]["parameters"].update(
                required_review_thread_resolution=False)),
            ("bypass", lambda s: s["rulesets/1"].update(bypass_actors=[{}])),
            ("tags", lambda s: s["rulesets/2"]["rules"].pop()),
            ("approval", lambda s: s[policy.ENV].update(protection_rules=[])),
            ("wrong owner", lambda s: s[policy.ENV]["protection_rules"][0]["reviewers"][0]
                ["reviewer"].update(login="another-user")),
            ("extra reviewer", lambda s: s[policy.ENV]["protection_rules"][0]["reviewers"].append(
                dict(type="Team", reviewer=dict(login="another-user")))),
            ("all branches", lambda s: s[policy.ENV].update(deployment_branch_policy=None)),
            ("other branch", lambda s: s[policy.POLICIES]["branch_policies"][0].update(name="release/*")),
            ("tag", lambda s: s[policy.POLICIES]["branch_policies"][0].update(type="tag")),
            ("partial", lambda s: s[policy.POLICIES].update(total_count=2)),
        ]:
            state = deepcopy(self.state)
            edit(state)
            for writer in (None, self.create):
                with self.subTest(name=name, apply=bool(writer)), self.assertRaises(ValueError):
                    policy.inspect(state.__getitem__, writer)
        self.assertFalse(self.changes)

    def test_policy_checked_before_transfer_and_after_approval(self):
        workflow = (package.ROOT / ".github/workflows/candidate.yml").read_text("utf-8")
        verify, publish = workflow.split("\n  publish:\n")
        for job, action in [(verify, "validate"), (publish, "publish")]:
            self.assertNotIn("--apply", job)
            self.assertLess(job.index("python3 -B scripts/release_policy.py"),
                            job.index(f"python3 -B scripts/release.py {action}"))
        self.assertIn("environment: compiler-release", publish)


class Release(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.out = self.root / "evidence"
        self.out.mkdir()
        self.sha = "a" * 40
        self.version = "0.1.0"
        self.tag = "v" + self.version
        self.archive = release.archive_path(self.out, self.version)
        self.env = dict(GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_REF="refs/heads/main",
                        GITHUB_SHA=self.sha, GITHUB_REPOSITORY="example/kakoi")
        for attr, value in (("ROOT", self.root), ("revision", lambda: self.sha),
                            ("compiler_version", lambda: self.version)):
            override = patch.object(release, attr, value)
            override.start()
            self.addCleanup(override.stop)
        for name in package.REQUIRED:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            if name in package.NOTICES:
                path.write_bytes((package.ROOT / name).read_bytes())
            else:
                path.write_text("fixture " + name)
        (self.root / "INSTALL.md").write_text(f"version={self.version}\n")
        (self.root / "docs").mkdir(exist_ok=True)
        (self.root / "docs/install.md").write_bytes((self.root / "INSTALL.md").read_bytes())
        for name in release.DOCUMENTS:
            (self.root / "docs" / name).write_text("@SHA@ @VERSION@")
        for name in release.EVIDENCE:
            (self.out / name).write_text("fixture " + name)
        (self.out / "compare.json").write_text(json.dumps(compare.expected_report()))
        self.tested = "".join(package.checksum(self.root / name, name)
                              for name in sorted(package.BIN | {package.RUNTIME}))
        self.prepare()
        self.main = self.sha
        self.tag_sha = self.sha
        self.previous = ""
        self.calls = []
        self.env["GITHUB_RUN_ATTEMPT"] = "2"
        self.native = self.root / "native"
        receipts = {}
        for target, key in native.SLOTS.items():
            directory = self.native / f"native-{self.sha}-2-{target}"
            with (patch.object(dist.installer, "host_target", return_value=target),
                  patch.object(dist, "cargo_inventory", side_effect=lambda target:
                               ([], {self.version}, native_fixture_graph(self.version, target))),
                  patch.object(dist, "system_observations", return_value=native_fixture_system()),
                  patch.object(dist, "banner"),
                  patch.object(dist.subprocess, "check_output",
                               side_effect=[self.sha, "rustc 1.85.1", f"host: {target}"])):
                products = self.root / "products"
                products.mkdir(exist_ok=True)
                for file in ("kakoi", "kakoic", "libkakoi_runtime.a",
                             "kakoi.exe", "kakoic.exe", "kakoi_runtime.lib"):
                    (products / file).write_text(target + file)
                package_dir = dist.build(directory, products)
                receipts[key] = self.sha + ":" + native.receipt(package_dir)
        self.env["KAKOI_NATIVE_RECEIPTS"] = json.dumps(receipts)
        self.installer = self.root / "installer"
        self.installer.mkdir()
        win_dir = self.native / f"native-{self.sha}-2-{windows_msi.TARGET}"
        package_dir = next(win_dir.iterdir())
        msi = self.installer / windows_msi.name(package_dir.name)
        msi.write_bytes(b"fixture MSI bytes")
        (self.installer / (msi.name + ".sha256")).write_text(
            f"{native.digest(msi)}  {msi.name}\n")
        archive = package_dir / (package_dir.name + ".zip")
        (self.installer / (msi.name + ".json")).write_bytes(dist.json_bytes(
            windows_msi.metadata(msi, archive, dist.verify(package_dir, windows_msi.TARGET))))
        self.env["KAKOI_INSTALLER_RECEIPT"] = self.sha + ":" + native.receipt(self.installer)
        self.files, self.pairs = release.preflight(self.out, self.tag, self.env, self.gh, stage=True)

    def prepare(self):
        for name in ("candidate.json", "SHA256SUMS", *release.DOCUMENTS):
            (self.out / name).unlink(missing_ok=True)
        (self.out / "installation.sha256").write_text(self.tested)
        self.archive.unlink(missing_ok=True)
        package.archive(self.root, self.version, self.archive)
        self.archive.with_suffix(".sha256").write_text(package.checksum(self.archive))
        (self.out / sbom.NAME).unlink(missing_ok=True)
        fixture_sbom(self.out / sbom.NAME, self.archive, self.version)
        release.seal(self.out, self.sha)
        self.env["KAKOI_VERIFIED_SUMS"] = hashlib.sha256((self.out / "SHA256SUMS").read_bytes()).hexdigest()

    def metadata(self):
        return {"tag_name": self.tag, "id": 42, "prerelease": False, "name": f"Kakoi {self.tag}",
                "body": (self.out / "RELEASE_NOTES.md").read_text("utf-8") + "\r\n"}

    def gh(self, *args):
        if args[:2] == ("release", "create"):
            self.calls.append(args)
            return "simulated"
        if args[:2] == ("release", "download"):
            self.calls.append(args)
            target = Path(args[args.index("--dir") + 1])
            for source in self.files:
                (target / source.name).write_bytes(source.read_bytes())
            return ""
        if "--slurp" in args:
            self.assertEqual(args[:3], ("api", "--paginate", "--slurp"))
            if args[3] == "repos/example/kakoi/releases?per_page=100":
                return json.dumps([[{"tag_name": "older"}],
                                   [dict(self.metadata(), draft=True)]])
            self.assertEqual(args[3], "repos/example/kakoi/releases/42/assets?per_page=100")
            items = [{"name": p.name, "id": i, "state": "uploaded", "size": p.stat().st_size,
                      "digest": "sha256:" + hashlib.sha256(p.read_bytes()).hexdigest()}
                     for i, p in enumerate(self.files, 1)]
            return json.dumps([items[:5], items[5:]])
        if args[:3] == ("api", "--method", "PATCH"):
            self.calls.append(args)
            return json.dumps(dict(self.metadata(), draft=False, html_url="simulated"))
        if args[:2] == ("attestation", "verify"):
            self.calls.append(args)
            path = Path(args[2])
            predicate = args[args.index("--predicate-type") + 1]
            sbom_path = next((s for a, s in self.pairs.values() if a == path), None)
            return json.dumps([{"verificationResult": {"statement": {
                "predicateType": predicate,
                "subject": [{"name": path.name, "digest": {
                    "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}}],
                "predicate": json.loads(sbom_path.read_bytes()) if predicate == provenance.SBOM else {},
            }}}])
        if "--paginate" in args:
            return self.previous
        if args[1].endswith("/git/ref/heads/main"):
            return self.main
        if "/git/ref/tags/" in args[1]:
            return json.dumps({"object": {"type": "tag", "sha": "b" * 40}})
        if "/git/tags/" in args[1]:
            return json.dumps({"object": {"type": "commit", "sha": self.tag_sha}})
        self.fail(args)

    def reject(self, **changes):
        with self.assertRaises(ValueError):
            release.publish(self.out, changes.pop("tag", self.tag), {**self.env, **changes}, self.gh)
        self.assertFalse(self.calls)

    def test_only_stable_dispatch_on_unchanged_main(self):
        for tag in ("spec-v0.1.0", "v0.1.0-dev", "v0.1.0-rc.1", "v00.1.0", "v0.1.1", ""):
            self.reject(tag=tag)
        with patch.object(release, "compiler_version", return_value="0.1.0-dev"):
            self.reject()
        self.reject(GITHUB_EVENT_NAME="pull_request")
        self.reject(GITHUB_EVENT_NAME="push")
        self.reject(GITHUB_REF="refs/heads/release/v0.1.0")
        self.reject(GITHUB_SHA="b" * 40)
        self.tag_sha = "b" * 40
        self.reject()
        self.tag_sha = self.sha
        self.main = "c" * 40
        self.reject()
        self.main = self.sha
        self.previous = "v0.0.1\nv0.1.0"
        self.reject()
        self.previous = ""
        release.publish(self.out, self.tag, self.env, self.gh)
        cmd = next(c for c in self.calls if c[:2] == ("release", "create"))
        self.assertIn("--verify-tag", cmd)
        self.assertIn("--draft", cmd)
        self.assertNotIn("--clobber", cmd)
        for asset in self.files:
            self.assertIn(str(asset), cmd)
        self.assertNotIn(str(self.archive), cmd)
        self.assertEqual(len(self.pairs), 7)
        self.assertEqual(sum(c[:3] == ("api", "--method", "PATCH") for c in self.calls), 1)
        index = json.loads((self.root / "manifests/candidate.json").read_bytes())
        for target, record in index["targets"].items():
            archive, document = self.pairs[native.SLOTS[target]]
            for file in (archive, document):
                self.assertTrue(record["attestations"][file.name].endswith("sha256:" + native.digest(file)))
        self.assertEqual(set(index["targets"]), set(dist.SYSTEM))
        verifications = [c for c in self.calls if c[:2] == ("attestation", "verify")]
        self.assertEqual(len(verifications), 23)
        for args in verifications:
            for flag, value in (("--repo", "example/kakoi"),
                                ("--signer-workflow", "example/kakoi/.github/workflows/candidate.yml"),
                                ("--source-ref", "refs/heads/main"),
                                ("--source-digest", self.sha)):
                self.assertEqual(args[args.index(flag) + 1], value)
        self.assertEqual([c[c.index("--predicate-type") + 1] for c in verifications],
                         [provenance.PROVENANCE] +
                         [provenance.PROVENANCE, provenance.PROVENANCE, provenance.SBOM] * 7 +
                         [provenance.PROVENANCE])
        self.assertEqual({Path(c[2]) for c in verifications},
                         {p for pair in self.pairs.values() for p in pair} |
                         {self.files[-1], next(p for p in self.files if p.suffix == ".msi")})
        self.assertEqual(self.calls[-1], ("api", "--method", "PATCH",
                                          "repos/example/kakoi/releases/42", "-F", "draft=false"))

    def test_sbom_schema_and_archive_membership(self):
        path = self.out / sbom.NAME
        original = json.loads(path.read_text())
        for change in [
            lambda d: d["packages"].remove(next(p for p in d["packages"] if p["name"] == "itoa")),
            lambda d: d["files"].pop(0),
            lambda d: d["files"][0]["checksums"].pop(0),
            lambda d: d["files"][0]["checksums"].append(d["files"][0]["checksums"][0].copy()),
            lambda d: d["files"][0]["checksums"][0].update(checksumValue="0" * 40),
            lambda d: next(p for p in d["packages"] if p["name"] == "itoa").pop("externalRefs"),
            lambda d: next(p for p in d["packages"] if p["name"] == "itoa")["externalRefs"][0].update(
                referenceLocator="pkg:cargo/itoa@0.0.0"),
            lambda d: d["packages"][0].update(sourceInfo="wrong repository"),
            lambda d: d["packages"][0].update(licenseConcluded="MIT"),
            lambda d: next(p for p in d["packages"] if p["name"] == "itoa").update(
                licenseConcluded="MIT"),
            lambda d: next(p for p in d["packages"] if p["name"] == "itoa").update(
                sourceInfo="wrong crate archive"),
            lambda d: next(p for p in d["packages"] if p["name"] == "kakoi-cli").update(
                licenseConcluded="NOASSERTION"),
            lambda d: d["packages"][0]["checksums"][0].update(checksumValue="0" * 64),
            lambda d: next(p for p in d["packages"] if p["name"] == "rust-std").update(
                versionInfo="1.99.0"),
            lambda d: d.update(spdxVersion="SPDX-0.0"),
        ]:
            changed = json.loads(json.dumps(original))
            change(changed)
            path.write_text(json.dumps(changed))
            with self.assertRaises((ValueError, jsonschema.ValidationError)):
                sbom.validate(path, self.archive, self.version)
        path.write_text(json.dumps(original))
        sbom.validate(path, self.archive, self.version)
        self.archive.write_bytes(b"changed")
        with self.assertRaises((ValueError, tarfile.ReadError)):
            sbom.validate(path, self.archive, self.version)

    def test_provenance_failures_block_publication(self):
        def reject_gh(*args):
            if args[:2] == ("attestation", "verify"):
                raise subprocess.CalledProcessError(1, args)
            return self.gh(*args)

        with self.assertRaises(subprocess.CalledProcessError):
            release.publish(self.out, self.tag, self.env, reject_gh)
        self.assertFalse(any(c[:2] == ("release", "create") for c in self.calls))
        self.calls.clear()

        def modified_gh(*args, kind):
            result = self.gh(*args)
            if args[:2] != ("attestation", "verify"):
                return result
            data = json.loads(result)
            statement = data[0]["verificationResult"]["statement"]
            if kind == "digest":
                statement["subject"][0]["digest"]["sha256"] = "0" * 64
            elif kind == "predicate" and statement["predicateType"] == provenance.SBOM:
                statement["predicate"] = {}
            elif kind == "empty":
                data = []
            return json.dumps(data)

        for kind in ("digest", "predicate", "empty"):
            with self.subTest(kind=kind), self.assertRaises(ValueError):
                release.publish(self.out, self.tag, self.env,
                                lambda *args: modified_gh(*args, kind=kind))
            self.assertFalse(any(c[:2] == ("release", "create") for c in self.calls))
            self.calls.clear()

    def test_all_seven_transfers_are_mandatory(self):
        for archive, document in self.pairs.values():
            directory = archive.parent.parent
            missing = self.root / "expired"
            directory.rename(missing)
            self.reject()
            missing.rename(directory)
            for path in archive.parent.iterdir():
                data = path.read_bytes()
                path.write_bytes(data + b" ")
                with self.assertRaisesRegex(ValueError, "changed transfer"):
                    native.packages(self.native, self.version, self.sha, self.env)
                path.write_bytes(data)
        self.reject(GITHUB_RUN_ATTEMPT="3")
        self.reject(KAKOI_NATIVE_RECEIPTS="{}")
        (self.native / "extra").mkdir()
        self.reject()

    def test_installer_receipt_and_metadata_are_mandatory(self):
        self.reject(KAKOI_INSTALLER_RECEIPT="")
        for path in self.installer.iterdir():
            original = path.read_bytes()
            path.write_bytes(original + b"x")
            self.reject()
            path.write_bytes(original)
        extra = self.installer / "unexpected"
        extra.write_bytes(b"x")
        self.reject()
        extra.unlink()
        self.installer.rename(self.root / "missing-installer")
        self.reject()

    def test_full_revision_and_tested_manifest_are_bound(self):
        # The archive stem only carries twelve hex digits.
        other = self.sha[:12] + "b" * 28
        for target in native.SLOTS:
            directory = self.native / f"native-{self.sha}-2-{target}"
            directory.rename(self.native / f"native-{other}-2-{target}")
        env = dict(self.env, KAKOI_NATIVE_RECEIPTS=self.env["KAKOI_NATIVE_RECEIPTS"].replace(self.sha, other))
        with self.assertRaisesRegex(ValueError, "wrong revision"):
            native.packages(self.native, self.version, other, env)
        self.assertFalse(self.calls)

    def test_last_attestation_failure_blocks_draft(self):
        def reject_last(*args):
            if (args[:2] == ("attestation", "verify") and Path(args[2]) == self.pairs["windows"][0]
                    and provenance.SBOM in args):
                return "[]"
            return self.gh(*args)
        with self.assertRaisesRegex(ValueError, "missing verified"):
            release.publish(self.out, self.tag, self.env, reject_last)
        self.assertFalse(any(c[0] == "release" for c in self.calls))

    def test_tag_move_or_missing_file_after_upload_blocks_publication(self):
        for failure in ("tag", "missing"):
            def drift(*args):
                result = self.gh(*args)
                if args[:2] == ("release", "download"):
                    if failure == "tag":
                        self.tag_sha = "d" * 40
                    else:
                        root = Path(args[args.index("--dir") + 1])
                        (root / self.pairs["intel"][0].name).unlink()
                return result
            with self.assertRaisesRegex(ValueError, "tag must|asset set"):
                release.publish(self.out, self.tag, self.env, drift)
            self.assertFalse(any(c[:3] == ("api", "--method", "PATCH") for c in self.calls))
            self.tag_sha = self.sha

    def test_draft_metadata_must_match_before_and_after_download(self):
        def changed(*args):
            response = self.gh(*args)
            downloaded = any(c[:2] == ("release", "download") for c in self.calls)
            if "--slurp" in args and "/releases?" in args[-1] and downloaded == after:
                pages = json.loads(response)
                pages[-1][0].update(change)
                return json.dumps(pages)
            return response

        for after in (False, True):
            for change in (dict(name="Other release"), dict(body="Other instructions"),
                           dict(prerelease=True), dict(draft=False)):
                self.calls.clear()
                with self.subTest(after=after, change=change), self.assertRaisesRegex(ValueError, "draft"):
                    release.publish(self.out, self.tag, self.env, changed)
                self.assertEqual(any(c[:2] == ("release", "download") for c in self.calls), after)
                self.assertFalse(any(c[:3] == ("api", "--method", "PATCH") for c in self.calls))

    def test_draft_snapshot_must_survive_download(self):
        def changed(*args):
            if "/releases/99/assets?" in args[-1]:
                return self.gh(*args[:-1], args[-1].replace("/99/", "/42/"))
            response = self.gh(*args)
            if "--slurp" not in args or not any(c[:2] == ("release", "download") for c in self.calls):
                return response
            pages = json.loads(response)
            if "/assets?" in args[3]:
                mutate(pages[-1])
            elif replace:
                pages[-1][0]["id"] = 99
            return json.dumps(pages)

        for replace, mutate in [
            (True, None),
            (False, lambda a: a.pop()),
            (False, lambda a: a.append(a[-1])),
            (False, lambda a: a[-1].update(id=500)),
            (False, lambda a: a[-1].update(digest=None)),
            (False, lambda a: a[-1].update(size=0)),
            (False, lambda a: a[-1].update(state="starter")),
        ]:
            self.calls.clear()
            with self.subTest(mutate=mutate), self.assertRaisesRegex(ValueError, "draft"):
                release.publish(self.out, self.tag, self.env, changed)
            self.assertFalse(any(c[:3] == ("api", "--method", "PATCH") for c in self.calls))

    def test_draft_preserves_all_tested_bytes(self):
        def tamper_gh(*args):
            result = self.gh(*args)
            if args[:2] == ("release", "download"):
                target = Path(args[args.index("--dir") + 1])
                (target / self.pairs["windows"][1].name).write_text("different")
            return result

        with self.assertRaisesRegex(ValueError, "draft release asset changed"):
            release.publish(self.out, self.tag, self.env, tamper_gh)
        self.assertTrue(any(c[:2] == ("release", "create") for c in self.calls))
        self.assertFalse(any(c[:3] == ("api", "--method", "PATCH") for c in self.calls))

    def test_archive_notices_and_evidence_are_bound(self):
        self.archive.write_bytes(b"corruption")
        self.reject()
        with self.assertRaises(ValueError):
            package.verify_checksum(self.archive)
        self.prepare()
        for name in package.NOTICES:
            path = self.root / name
            original = path.read_bytes()
            path.write_text("different")
            self.reject()
            path.unlink()
            self.reject()
            path.write_bytes(original)
        (self.out / "compare.json").write_text("changed")
        self.reject()
        with self.assertRaises(ValueError):
            release.seal(self.out, "b" * 40)

    def test_blank_notices_prevent_sealing(self):
        for name in package.NOTICES:
            source = self.root / name
            original = source.read_bytes()
            source.write_text("  \n")
            with self.assertRaisesRegex(ValueError, "empty or changed notice"):
                self.prepare()
            source.write_bytes(original)

    def test_changed_notice_prevents_sealing_even_with_valid_checksum(self):
        (self.out / "SHA256SUMS").unlink()
        for name in package.NOTICES:
            source = self.root / name
            original = source.read_bytes()
            source.write_text("updated after packaging")
            with self.assertRaisesRegex(ValueError, "empty or changed notice"):
                release.seal(self.out, self.sha)
            self.assertFalse((self.out / "SHA256SUMS").exists())
            source.write_bytes(original)

    def test_seal_rejects_matching_but_misversioned_guides(self):
        for text in ["version=0.1.0-dev", "missing assignment", "version=0.1.0\nversion=0.1.0"]:
            for name in ("INSTALL.md", "docs/install.md"):
                (self.root / name).write_text(text)
            with self.subTest(text=text), self.assertRaisesRegex(ValueError, "guide version"):
                self.prepare()

    def test_seal_rejects_stale_instructions_and_examples(self):
        for name in package.GUIDE_FILES:
            with self.subTest(name=name):
                for file in ("candidate.json", "SHA256SUMS", *release.DOCUMENTS):
                    (self.out / file).unlink(missing_ok=True)
                path = self.root / name
                original = path.read_bytes()
                path.write_text("stale")
                self.archive.unlink()
                package.archive(self.root, self.version, self.archive)
                self.archive.with_suffix(".sha256").write_text(package.checksum(self.archive))
                (self.out / sbom.NAME).unlink()
                fixture_sbom(self.out / sbom.NAME, self.archive, self.version)
                path.write_bytes(original)
                with self.assertRaisesRegex(ValueError, "changed packaged file"):
                    release.seal(self.out, self.sha)

    def test_seal_rejects_missing_cases_and_mixed_binaries(self):
        report = self.out / "compare.json"
        original = report.read_bytes()
        report.write_text("{}")
        with self.assertRaisesRegex(ValueError, "unexpected comparison"):
            self.prepare()
        report.write_bytes(original)
        (self.root / "bin/kakoi").write_bytes(b"another build")
        with self.assertRaisesRegex(ValueError, "tested installation"):
            self.prepare()

    def test_substituted_manifest_and_evidence_do_not_change_verified_digest(self):
        self.reject(KAKOI_VERIFIED_SUMS="")
        (self.out / "compiler.log").write_text("different build")
        (self.out / "SHA256SUMS").write_text(release.inventory(release.assets(self.out, self.version)))
        self.reject()

    def test_candidate_cannot_be_resealed(self):
        with self.assertRaises((FileExistsError, ValueError)):
            release.seal(self.out, self.sha)

    def test_archive_layout_and_duplicate_publication(self):
        with self.assertRaises(FileExistsError):
            package.archive(self.root, self.version, self.archive)
        with self.assertRaises(ValueError):
            package.unpack(self.archive, "0.2.0", self.out / "bad version")
        for name in ("../outside", "extra", "bin/kakoi"):
            with tarfile.open(self.archive, "w:gz") as tar:
                entry = tarfile.TarInfo(f"{package.basename(self.version)}/{name}")
                entry.type = tarfile.SYMTYPE
                entry.linkname = "/tmp"
                tar.addfile(entry)
            with self.assertRaises(ValueError):
                package.unpack(self.archive, self.version, self.out / "bad")
        self.assertFalse((self.out / "outside").exists())


if __name__ == "__main__":
    unittest.main()
