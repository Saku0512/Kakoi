"""Generate byte-exact Coq checks for the specification examples and an optional file."""

import argparse
from pathlib import Path
import re

from grammar import parse_rules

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


def programs():
    """Require an explicit expectation for every complete example."""
    blocks = re.findall(rb"^```text\n(.*?)^```$", SPEC.read_bytes(),
                        re.DOTALL | re.MULTILINE)
    sources = [b for b in blocks if re.search(rb"^fn main\(", b, re.MULTILINE)]
    if len(sources) != 4:
        raise SystemExit("Update expectations for the complete specification examples")
    opening, status, battle, ownership = sources
    if (opening != example() or battle != attack()
            or b"type Status is" not in status or b"fn derive(" not in ownership
            or b"fn select(" not in ownership):
        raise SystemExit("Complete specification examples changed order or identity")
    return status, ownership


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
Require Import Bindings SpecProgram Modules Attack ModuleTests Coverage Correspondence Diagnostics SourceLaws Checking CheckingLaws ModelReport.
Import ListNotations.""")
    rules = list(parse_rules(SPEC.read_text(encoding="utf-8")))
    if not all(re.fullmatch(r"[a-zA-Z][a-zA-Z0-9]*", name) for name in rules):
        raise SystemExit("Unexpected EBNF rule name")
    print("Open Scope string_scope.")
    print('Definition draftRules := ["' + '";"'.join(rules) + '"].')
    print("""Example all_productions_exercised : covers draftRules = true.
Proof. vm_compute. reflexivity. Qed.""")
    emit_input("fromDraft", example())
    print("""Example exact_source_bytes : fromDraft = firstProgram.
Proof. vm_compute. reflexivity. Qed.
Theorem draft_program_safe : Bindings.fileSafe 120 fromDraft.
Proof. rewrite exact_source_bytes. exact first_safe. Qed.
Theorem draft_opening_module_safe : Modules.fileSafe 120 fromDraft.
Proof. apply Modules.typecheck_sound. vm_compute. reflexivity. Qed.""")
    emit_input("fromStatements", attack())
    print("""Example exact_attack_bytes : fromStatements = attackSource.
Proof. vm_compute. reflexivity. Qed.
Theorem draft_attack_safe : Modules.fileSafe 120 fromStatements.
Proof. rewrite exact_attack_bytes. exact attack_file_safe. Qed.""")
    status, ownership = programs()
    emit_input("fromNames", status)
    print("""Theorem draft_status_safe : Modules.fileSafe 120 fromNames.
Proof. apply Modules.typecheck_sound. vm_compute. reflexivity. Qed.""")
    emit_input("fromReturning", ownership)
    print("""Example draft_declared_return_destinations_reject : Modules.typeCheck 120 fromReturning = false.
Proof. vm_compute. reflexivity. Qed.""")
    for name in ("fromDraft", "fromStatements", "fromNames"):
        print(f"""Theorem agreement_{name} : agreement 120 {name}.
Proof. apply checker_agreement. vm_compute. reflexivity. Qed.""")
    if args.source:
        data = args.source.read_bytes()
        emit_input("fromFile", data)
        print("Definition inputDepth := Modules.inputBudget fromFile.")
        print("""Set Printing Width 10000.
Eval vm_compute in diagnose03 fromFile.
Example input_accepted : Modules.typeCheck inputDepth fromFile = true.
Proof. vm_compute. first [ reflexivity | fail 1 "Input rejected by Kakoi" ]. Qed.
Theorem input_no_diagnostic : Diagnostics.explain fromFile = None.
Proof. apply Diagnostics.verdict_exact. exact input_accepted. Qed.
Theorem input_derivation : exists! fs, sourceDerivation inputDepth fromFile fs.
Proof. destruct (derive_or_diagnose fromFile) as [H|[_ [e [E _]]]];[exact H|rewrite input_no_diagnostic in E;discriminate]. Qed.
Theorem input_ready : exists! fs, checkProgram fromFile = Ready fs.
Proof. destruct input_derivation as [fs [D U]].
  exists fs. split;[apply default_exact,D|intros g H;apply U,default_exact,H]. Qed.
Theorem input_safe : Modules.fileSafe inputDepth fromFile.
Proof. apply Modules.typecheck_sound, input_accepted. Qed.
Theorem input_agreement : agreement inputDepth fromFile.
Proof. apply checker_agreement, input_accepted. Qed.""")


if __name__ == "__main__":
    main()
