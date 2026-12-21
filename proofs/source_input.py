"""Generate byte-exact Coq checks for the draft examples and an optional file."""

import argparse
from pathlib import Path
import re

SPEC = Path(__file__).resolve().parent.parent / "docs" / "language-specification.md"


def example():
    section = SPEC.read_bytes().split(b"\n## Source and execution\n", 1)
    if len(section) != 2:
        raise SystemExit("Missing 'Source and execution' section")
    blocks = re.findall(rb"^```text\n(.*?)^```$", section[1].split(b"\n## ", 1)[0],
                        re.DOTALL | re.MULTILINE)
    if len(blocks) != 1:
        raise SystemExit("Expected one program under 'Source and execution'")
    return blocks[0]


def attack():
    section = SPEC.read_bytes().split(b"\n### Statements\n", 1)
    if len(section) != 2:
        raise SystemExit("Missing 'Statements' section")
    blocks = re.findall(rb"^```text\n(.*?)^```$", section[1].split(b"\n#### ", 1)[0],
                        re.DOTALL | re.MULTILINE)
    if len(blocks) != 1 or b"fn attack(" not in blocks[0]:
        raise SystemExit("Expected the attack program under 'Statements'")
    return blocks[0]


def emit_input(name, data):
    # Emit only numbers derived from bytes. User text never becomes Coq syntax.
    print(f"Definition {name} := string_of_list_ascii (map ascii_of_nat [")
    for index in range(0, len(data), 24):
        print("  " + (";" if index else "") + ";".join(map(str, data[index:index+24])))
    print("]).")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, nargs="?")
    args = parser.parse_args()
    print("""From Coq Require Import Ascii String List.
Require Import Bindings SpecProgram Modules Attack.
Import ListNotations.""")
    emit_input("fromDraft", example())
    print("""Example exact_source_bytes : fromDraft = firstProgram.
Proof. vm_compute. reflexivity. Qed.
Theorem draft_program_safe : Bindings.fileSafe 120 fromDraft.
Proof. rewrite exact_source_bytes. exact first_safe. Qed.""")
    emit_input("fromStatements", attack())
    print("""Example exact_attack_bytes : fromStatements = attackSource.
Proof. vm_compute. reflexivity. Qed.
Theorem draft_attack_safe : Modules.fileSafe 120 fromStatements.
Proof. rewrite exact_attack_bytes. exact attack_file_safe. Qed.""")
    if args.source:
        emit_input("fromFile", args.source.read_bytes())
        print("""Example input_accepted : Modules.typeCheck 120 fromFile = true.
Proof. vm_compute. reflexivity. Qed.
Theorem input_safe : Modules.fileSafe 120 fromFile.
Proof. apply Modules.typecheck_sound, input_accepted. Qed.""")


if __name__ == "__main__":
    main()
