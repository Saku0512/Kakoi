"""Package the verified Windows archive as a per-user WiX MSI."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile
import uuid
import xml.etree.ElementTree as ET

import native_dist
from native_dist import require

TARGET = "x86_64-pc-windows-msvc"
WIX_VERSION = "6.0.2"
UPGRADE_CODE = "D22E05C1-70CD-4BD5-9B62-D148B3C89876"
NAMESPACE = uuid.UUID("8d9b378b-9028-4d23-a71b-d68f625e0b01")
XMLNS = "http://wixtoolset.org/schemas/v4/wxs"
UI = "http://wixtoolset.org/schemas/v4/wxs/ui"


def name(stem):
    return stem + ".msi"


def metadata(msi, archive, manifest):
    return {"schema": 1, "version": manifest["version"], "target": TARGET,
            "revision": manifest["revision"], "archive": archive.name,
            "archive_sha256": native_dist.sha(archive.read_bytes()),
            "msi": msi.name, "msi_sha256": native_dist.sha(msi.read_bytes()),
            "sbom": archive.name.removesuffix(".zip") + ".sbom.spdx.json",
            "provenance": "GitHub Actions release attestation (required before publication)",
            "code_signing": "unsigned", "wix_version": WIX_VERSION}


def wxs(payload, manifest, license_rtf=None):
    version = manifest["version"]
    require(re.fullmatch(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)", version),
            "MSI requires a three-part numeric version")
    ET.register_namespace("", XMLNS)
    ET.register_namespace("ui", UI)
    def element(parent, tag, **attrs):
        return ET.SubElement(parent, f"{{{XMLNS}}}{tag}", attrs)
    root = ET.Element(f"{{{XMLNS}}}Wix")
    package = element(root, "Package", Name="Kakoi", Manufacturer="Saku0512",
                      Version=version, UpgradeCode=UPGRADE_CODE, Scope="perUser")
    element(package, "MajorUpgrade", Schedule="afterInstallInitialize",
            DowngradeErrorMessage="A newer Kakoi version is already installed.")
    element(package, "MediaTemplate", EmbedCab="yes")
    if license_rtf is not None:
        element(package, "WixVariable", Id="WixUILicenseRtf", Value=str(license_rtf))
    standard = element(package, "StandardDirectory", Id="LocalAppDataFolder")
    vendor = element(standard, "Directory", Id="KakoiVendor", Name="Saku0512")
    install = element(vendor, "Directory", Id="INSTALLFOLDER", Name="Kakoi")
    dirs = {"": install}
    core = element(package, "Feature", Id="Core", Title="Kakoi", Level="1",
                   AllowAbsent="no", ConfigurableDirectory="INSTALLFOLDER")
    for index, path in enumerate(sorted(payload)):
        parts = Path(path).parts
        parent = ""
        for part in parts[:-1]:
            child = "/".join(filter(None, (parent, part)))
            if child not in dirs:
                dirs[child] = element(dirs[parent], "Directory", Id=f"Dir{len(dirs)}", Name=part)
            parent = child
        component = element(dirs[parent], "Component", Id=f"Payload{index}",
                            Guid=str(uuid.uuid5(NAMESPACE, path)).upper())
        element(component, "File", Id=f"File{index}", Source=str(Path(payload[path]).resolve()),
                Name=parts[-1], KeyPath="yes")
        element(core, "ComponentRef", Id=f"Payload{index}")
    path_component = element(install, "Component", Id="UserPath",
                             Guid=str(uuid.uuid5(NAMESPACE, "user-path")).upper())
    element(path_component, "RegistryValue", Root="HKCU", Key=r"Software\Saku0512\Kakoi",
            Name="PathFeature", Type="integer", Value="1", KeyPath="yes")
    element(path_component, "Environment", Id="KakoiPath", Name="PATH", Action="set",
            Part="last", System="no", Permanent="no", Value="[INSTALLFOLDER]bin")
    optional = element(package, "Feature", Id="PathFeature", Title="Add Kakoi to user PATH",
                       Description="Add the Kakoi bin directory to your user PATH", Level="2")
    element(optional, "ComponentRef", Id="UserPath")
    ET.SubElement(package, f"{{{UI}}}WixUI", {"Id": "WixUI_FeatureTree",
                                               "InstallDirectory": "INSTALLFOLDER"})
    return ET.tostring(root, encoding="unicode", xml_declaration=True)


def build(package_dir, output):
    manifest = native_dist.verify(package_dir, TARGET)
    archive = package_dir / (package_dir.name + ".zip")
    files = native_dist.archive_contents(archive, package_dir.name, TARGET)
    require(manifest["files"] == {k: native_dist.sha(v) for k, v in files.items()
                                    if k != "manifest.json"}, "archive payload changed")
    require(not output.exists(), "installer destination already exists")
    output.mkdir(parents=True)
    try:
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            payload = {}
            for path, data in files.items():
                dest = stage / path
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
                payload[path] = dest
            source = stage / "kakoi.wxs"
            license_rtf = stage / "license.rtf"
            license_text = files["LICENSE"].decode("utf-8")
            escaped = license_text.replace("\\", "\\\\").replace("{", "\\{").replace("}", "\\}")
            license_rtf.write_text("{\\rtf1\\ansi " + escaped.replace("\n", "\\par\n") + "}",
                                   encoding="utf-8")
            source.write_text(wxs(payload, manifest, license_rtf), encoding="utf-8")
            msi = output / name(package_dir.name)
            subprocess.run(["wix", "build", "-arch", "x64", "-pdbtype", "none",
                            "-ext", "WixToolset.UI.wixext/6.0.2",
                            "-out", str(msi), str(source)], check=True)
            require(msi.is_file() and msi.stat().st_size > 0, "empty MSI")
            (output / (msi.name + ".sha256")).write_text(
                f"{native_dist.sha(msi.read_bytes())}  {msi.name}\n", encoding="ascii")
            (output / (msi.name + ".json")).write_bytes(
                native_dist.json_bytes(metadata(msi, archive, manifest)))
    except BaseException:
        for file in output.iterdir():
            file.unlink()
        output.rmdir()
        raise
    verify(output, package_dir)
    return msi


def verify(output, package_dir):
    manifest = native_dist.verify(package_dir, TARGET)
    msi = output / name(package_dir.name)
    sidecar = output / (msi.name + ".sha256")
    document = output / (msi.name + ".json")
    require(output.is_dir() and not output.is_symlink() and
            set(output.iterdir()) == {msi, sidecar, document} and
            all(p.is_file() and not p.is_symlink() and p.stat().st_size for p in output.iterdir()),
            "missing or extra MSI assets")
    digest = native_dist.sha(msi.read_bytes())
    require(sidecar.read_text("ascii") == f"{digest}  {msi.name}\n", "MSI checksum mismatch")
    archive = package_dir / (package_dir.name + ".zip")
    expected = metadata(msi, archive, manifest)
    require(json.loads(document.read_bytes()) == expected and
            document.read_bytes() == native_dist.json_bytes(expected), "MSI metadata mismatch")
    return msi, document


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("package", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    build(args.package, args.destination)
