"""Validate the exact produced SPDX documents using pinned spdx-tools."""
import argparse
from pathlib import Path

from spdx_tools.spdx.parser.parse_anything import parse_file
from spdx_tools.spdx.validation.document_validator import validate_full_spdx_document


def validate_documents(root, expected_count):
    if not root.is_dir() or root.is_symlink():
        raise ValueError(f"missing SPDX artifact directory: {root}")
    documents = sorted(root.rglob("*sbom.spdx.json"))
    if len(documents) != expected_count or any(not p.is_file() or p.is_symlink()
                                               for p in documents):
        raise ValueError(f"expected {expected_count} regular SPDX documents, found {len(documents)}")
    for path in documents:
        problems = validate_full_spdx_document(parse_file(str(path)))
        if problems:
            raise ValueError(f"invalid SPDX document {path}: {problems}")
    return documents


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("count", type=int)
    args = parser.parse_args()
    for document in validate_documents(args.directory, args.count):
        print("Validated SPDX", document)
