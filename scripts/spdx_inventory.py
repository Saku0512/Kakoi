"""Small, platform-independent SPDX component helpers."""
import hashlib
import re
from urllib.parse import quote

CRATES_IO_SOURCE = "registry+https://github.com/rust-lang/crates.io-index"
SOURCE_REPOSITORY = "https://github.com/Saku0512/Kakoi"
SHIPPED_WORKSPACE = {"kakoi-cli", "kakoi-runtime"}


def spdx_license_expression(declared):
    # Older Cargo manifests use this slash spelling for a choice of licenses.
    if declared == "MIT/Apache-2.0":
        return "MIT OR Apache-2.0"
    if "/" in declared:
        raise ValueError(f"unreviewed Cargo SPDX license declaration: {declared}")
    return declared


def require_crates_io(source):
    if source != CRATES_IO_SOURCE:
        raise ValueError(f"unsupported Cargo registry for crates.io PURL: {source}")


def file_checksums(contents):
    # SPDX 2.3 requires SHA-1 for files; SHA-256 remains the integrity digest.
    return [{"algorithm": "SHA1", "checksumValue": hashlib.sha1(contents).hexdigest()},
            {"algorithm": "SHA256", "checksumValue": hashlib.sha256(contents).hexdigest()}]


def cargo_external_refs(name, version):
    return [{"referenceCategory": "PACKAGE-MANAGER", "referenceType": "purl",
             "referenceLocator": f"pkg:cargo/{quote(name, safe='')}@{quote(version, safe='')}"}]


def check_file_checksums(records, expected):
    actual = {row["fileName"].removeprefix("./"): row["checksums"]
              for row in records if row["fileName"].startswith("./")}
    if len(actual) != len(records) or set(actual) != set(expected):
        raise ValueError("SBOM archive file inventory mismatch")
    for name, expected_checksums in expected.items():
        checksums = actual[name]
        if (len(checksums) != 2 or
                {row["algorithm"]: row["checksumValue"] for row in checksums} !=
                {row["algorithm"]: row["checksumValue"] for row in expected_checksums}):
            raise ValueError(f"SBOM SHA-1/SHA-256 file checksums mismatch: {name}")


def paired_dependencies_ref(archive_name):
    if not re.fullmatch(r"kakoi-[A-Za-z0-9.+_-]+", archive_name):
        raise ValueError("invalid paired dependency metadata name")
    return [{"referenceCategory": "OTHER", "referenceType": "kakoi-dependencies-json",
             "referenceLocator": archive_name + ".dependencies.json",
             "comment": "Paired target requirements; its sbom_sha256 and archive_sha256 bind both artifacts."}]


def source_info(revision):
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("invalid source commit")
    return f"Repository {SOURCE_REPOSITORY}; exact source commit {revision}"


def check_cargo_purls(packages, external, companion=None):
    for row in packages:
        key = (row["name"], row.get("versionInfo"))
        expected = (paired_dependencies_ref(companion) if companion and row["SPDXID"] == "SPDXRef-Distribution"
                    else cargo_external_refs(*key) if key in external else None)
        if row.get("externalRefs") != expected:
            raise ValueError(f"SBOM Cargo PURL mismatch: {key}")


def cargo_key(name, version):
    return f"{name}@{version}"


def parse_cargo_tree(output):
    """Read the target-filtered Cargo tree, retaining direct parent-child pairs."""
    active, features, pairs, stack = {}, {}, set(), []
    for line in output.splitlines():
        if not line:
            stack = []
            continue
        match = re.fullmatch(r"(\d+)([^|]+)\|([^|]*)\|([^|]*)", line)
        if not match:
            raise ValueError(f"invalid Cargo tree row: {line}")
        depth, identity, license_id, feature_list = match.groups()
        depth = int(depth)
        name, version, *_ = identity.split()
        key = (name, version.removeprefix("v"))
        selected = set(filter(None, feature_list.split(",")))
        if key in active and (active[key] != license_id or features[key] != selected):
            raise ValueError(f"inconsistent Cargo feature resolution: {key}")
        if depth > len(stack) or (depth == 0 and stack):
            raise ValueError("invalid Cargo tree depth")
        if depth:
            pairs.add((stack[depth - 1], cargo_key(*key)))
        stack[depth:] = [cargo_key(*key)]
        active[key], features[key] = license_id, selected
    return active, features, pairs


def target_applies(selector, target, cfg):
    """Evaluate a Cargo target selector against rustc's target cfg facts."""
    if selector is None:
        return True
    if not selector.startswith("cfg("):
        return selector == target
    tokens = re.findall(r'\s*(?:[A-Za-z_][A-Za-z_0-9]*|"(?:\\.|[^"\\])*"|[=(),])', selector)
    if "".join(tokens).replace(" ", "") != re.sub(r"\s+", "", selector):
        raise ValueError(f"unsupported Cargo target selector: {selector}")
    tokens = [token.strip() for token in tokens]
    pos = 0

    def expression():
        nonlocal pos
        if pos >= len(tokens) or not re.fullmatch(r"[A-Za-z_][A-Za-z_0-9]*", tokens[pos]):
            raise ValueError(f"invalid Cargo target selector: {selector}")
        name = tokens[pos]
        pos += 1
        if pos < len(tokens) and tokens[pos] == "(":
            pos += 1
            values = []
            while pos < len(tokens) and tokens[pos] != ")":
                values.append(expression())
                if pos < len(tokens) and tokens[pos] == ",":
                    pos += 1
                elif pos < len(tokens) and tokens[pos] != ")":
                    raise ValueError(f"invalid Cargo target selector: {selector}")
            if pos >= len(tokens):
                raise ValueError(f"invalid Cargo target selector: {selector}")
            pos += 1
            if name == "cfg" or name == "not":
                if len(values) != 1:
                    raise ValueError(f"invalid Cargo target selector: {selector}")
                return values[0] if name == "cfg" else not values[0]
            if name == "all":
                return all(values)
            if name == "any":
                return any(values)
            raise ValueError(f"unsupported Cargo target selector: {selector}")
        if pos < len(tokens) and tokens[pos] == "=":
            pos += 1
            if pos >= len(tokens) or not tokens[pos].startswith('"'):
                raise ValueError(f"invalid Cargo target selector: {selector}")
            value = tokens[pos]
            pos += 1
            return f"{name}={value}" in cfg
        return name in cfg

    result = expression()
    if pos != len(tokens):
        raise ValueError(f"invalid Cargo target selector: {selector}")
    return result


def reachable(roots, edges, normal_only=False):
    seen, pending = set(roots), list(roots)
    while pending:
        parent = pending.pop()
        for edge in edges:
            if edge["from"] == parent and (not normal_only or edge["kind"] == "normal"):
                child = edge["to"]
                if child not in seen:
                    seen.add(child)
                    pending.append(child)
    return seen


def check_cargo_graph(graph, rows, workspace, target):
    """Check a serialized release graph without needing Cargo on the consuming host."""
    if set(graph) != {"target", "profile", "roots", "features", "edges"} or \
            graph["target"] != target or graph["profile"] != "release":
        raise ValueError("wrong Cargo target or build profile")
    roots = set(graph["roots"])
    expected_roots = {cargo_key(name, version) for name, version in workspace}
    external = {cargo_key(row["name"], row["version"]) for row in rows}
    nodes = roots | external
    if (roots != expected_roots or len(graph["roots"]) != len(roots) or
            set(graph["features"]) != nodes or
            any(not isinstance(value, list) or value != sorted(set(value)) or
                not all(isinstance(item, str) for item in value)
                for value in graph["features"].values())):
        raise ValueError("invalid Cargo roots or feature selection")
    edges = graph["edges"]
    if (edges != sorted(edges, key=lambda e: (e["from"], e["to"], e["kind"])) or
            len({(e["from"], e["to"], e["kind"]) for e in edges}) != len(edges) or
            any(set(e) != {"from", "to", "kind"} or e["from"] not in nodes or
                e["to"] not in nodes or e["kind"] not in ("normal", "build")
                for e in edges) or reachable(roots, edges) != nodes):
        raise ValueError("invalid Cargo direct dependency graph")
    shipped = {key for key in roots if key.split("@", 1)[0] in SHIPPED_WORKSPACE}
    if {key.split("@", 1)[0] for key in shipped} != SHIPPED_WORKSPACE:
        raise ValueError("missing distributed Cargo root")
    normal = reachable(shipped, edges, normal_only=True)
    if any(row["scope"] != ("normal" if cargo_key(row["name"], row["version"]) in normal
                             else "build-only") for row in rows):
        raise ValueError("Cargo scope differs from distributed products")
    return normal


def resolved_cargo_graph(metadata, active, features, workspace, target, visible_pairs, target_cfg):
    """Use target-filtered Cargo resolution and the exact tree's active features."""
    packages = {p["id"]: p for p in metadata["packages"]}
    selected = {pid: p for pid, p in packages.items()
                if (p["name"], p["version"]) in active}
    keys = {pid: cargo_key(p["name"], p["version"]) for pid, p in selected.items()}
    if len(keys) != len(set(keys.values())) or set(active) != {
            (p["name"], p["version"]) for p in selected.values()}:
        raise ValueError("ambiguous or missing Cargo package identity")
    roots = sorted(keys[pid] for pid in metadata["workspace_members"] if pid in keys)
    if {key.split("@", 1)[0] for key in roots} != workspace:
        raise ValueError("incomplete Cargo workspace roots")
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"] if n["id"] in selected}
    if set(nodes) != set(selected):
        raise ValueError("incomplete target-filtered Cargo resolution")
    edges = set()
    for pid, node in nodes.items():
        for dep in node["deps"]:
            if dep["pkg"] not in selected:
                continue
            for kind in dep["dep_kinds"]:
                if kind["kind"] in (None, "build") and \
                        (keys[pid], keys[dep["pkg"]]) in visible_pairs and \
                        target_applies(kind.get("target"), target, target_cfg):
                    edges.add((keys[pid], keys[dep["pkg"]], kind["kind"] or "normal"))
    graph = {"target": target, "profile": "release", "roots": roots,
             "features": {cargo_key(*key): sorted(features[key]) for key in sorted(active)},
             "edges": [dict(zip(("from", "to", "kind"), edge)) for edge in sorted(edges)]}
    # Caller checks the exact external rows and scopes after it has read the notices.
    if reachable(roots, graph["edges"]) != set(graph["features"]):
        raise ValueError("Cargo resolution contains unreachable or dev-only components")
    if {(a, b) for a, b, _ in edges} != visible_pairs:
        raise ValueError("Cargo resolution differs from target-filtered direct dependencies")
    return graph
