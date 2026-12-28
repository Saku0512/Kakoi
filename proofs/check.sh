#!/bin/sh
# Run from any directory. Keep all generated proof objects in a fresh directory.
set -eu
comparison=
if [ "$#" = 2 ] && [ "$1" = --compare ] && [ -n "$2" ]; then
  case "$2" in /*) comparison=$2 ;; *) comparison="$PWD/$2" ;; esac
  if [ -e "$comparison" ] || [ -L "$comparison" ]; then
    echo "Refusing to overwrite $comparison" >&2
    exit 2
  fi
  set --
elif [ "$#" -gt 1 ] || [ "${1:-}" = --compare ]; then
  echo "Usage: $0 [source.koi | --compare REPORT.json]" >&2
  exit 2
fi
if [ "$#" = 1 ]; then
  case "$1" in /*) ;; *) set -- "$PWD/$1" ;; esac
fi
cd "$(dirname "$0")"
proofs=$PWD
if [ -n "${KAKOI_PROOF_BUILD_DIR:-}" ]; then
  case "$KAKOI_PROOF_BUILD_DIR" in
    /*) ;;
    *) echo "KAKOI_PROOF_BUILD_DIR must be an absolute path" >&2; exit 2 ;;
  esac
  if [ ! -d "$KAKOI_PROOF_BUILD_DIR" ] || [ -L "$KAKOI_PROOF_BUILD_DIR" ]; then
    echo "KAKOI_PROOF_BUILD_DIR must name a real directory" >&2
    exit 2
  fi
  scratch=$(cd "$KAKOI_PROOF_BUILD_DIR" && pwd -P)
  case "$scratch/" in
    "$proofs/"*) echo "KAKOI_PROOF_BUILD_DIR must be outside the proof sources" >&2; exit 2 ;;
  esac
  if [ -n "$(find "$scratch" -mindepth 1 -maxdepth 1 -print -quit)" ]; then
    echo "KAKOI_PROOF_BUILD_DIR must be empty" >&2
    exit 2
  fi
else
  scratch=$(mktemp -d)
  trap 'rm -rf "$scratch"' EXIT
fi
# Compile independent specifications in the empty directory first.
# A dependency on any checker or bridge .vo must fail at this point.
specs="DraftText DraftNumbers DraftEffects DraftChoices DraftRanges DraftReports DraftPatterns DraftOutput DraftProfiles DraftLimits DraftControl DraftLexemes DraftQuotes DraftTokens DraftDecisions DraftOrder"
units="$specs Kakoi Binary64 Domains Probability Effects Paths Programs Bridge Frontend Statements Selection Examples Surface FamilyCheck Forms SyntaxExamples Runtime Actions Calls Language Direct PathLaws StaticReads Refinements Sampling Elaboration Integration Recognition Grammar GrammarTests Literals Comparisons Showcase Patterns Scheduling Lexing SourceFiles Escapes Scanning Bindings SpecProgram Spans SpanLaws ModuleCheck RankLaws Judgments Rules Permissions Schema DrawLaws SourceTypes Values BoundLaws Verdicts WriteLaws TicketLaws Aggregates Models Inline Contracts Expressions ValueLaws Declarations Formatting DecimalLaws Modules Attack ModuleTests ExtendedTests Regression Coverage Correspondence Conformance Diagnostics DiagnosticTests GrammarLaws CreditLaws IterationLaws OddsLaws DeclarationLaws SourceLaws FailureLaws ArgumentLaws NumberBridge EffectBridge BandBridge SamplingBridge TextBridge RangeBridge ReportBridge PatternBridge OutputBridge ProfileBridge LimitBridge ControlBridge LexemeBridge QuoteBridge TokenBridge Located DecisionBridge Checking CheckingLaws ModelReport DecisionTests"
python3 grammar.py --check
for file in *.v; do
  case " $units " in
    *" ${file%.v} "*) ;;
    *) echo "Coq file is missing from the audit: $file" >&2; exit 1 ;;
  esac
done
jobs=${KAKOI_PROOF_JOBS:-1}
case "$jobs" in
  1|2|3|4) ;;
  *) echo "KAKOI_PROOF_JOBS must be 1, 2, 3 or 4" >&2; exit 2 ;;
esac
# Preserve the serial input-file diagnostic and the default local toolchain.
if [ "$#" = 1 ]; then jobs=1; fi
cd "$scratch"
coqc -v
if [ "$jobs" != 1 ]; then
  # Do not expose checker sources to the scheduler during the first phase.
  for unit in $specs; do cp "$proofs/$unit.v" .; done
  coqdep *.v > dependencies.mk
  make -rR -j "$jobs" -f "$proofs/parallel.mk" objects
fi
for unit in $units; do
  if [ ! -f "$unit.v" ]; then cp "$proofs/$unit.v" .; fi
done
(cd "$proofs" && python3 -B source_input.py "$@") > SourceAudit.v
units="$units SourceAudit"
if [ "$jobs" != 1 ]; then
  coqdep *.v > dependencies.mk
  make -rR -j "$jobs" -f "$proofs/parallel.mk" objects
fi
: > AuditRequires.v
: > AuditAssumptions.v
for unit in $units; do
  if [ "$jobs" = 1 ]; then
    if ! coqc -q "$unit.v"; then
      if [ "$unit" = SourceAudit ] && [ "$#" = 1 ]; then
        printf 'Cannot certify %s. See the diagnostic above.\n' "$1" >&2
      fi
      exit 1
    fi
  else
    test -s "$unit.vo"
  fi
  echo "Require $unit." >>AuditRequires.v
  # Public results start in column one. These files use one level of modules.
  awk -v unit="$unit" '
    /^Module [[:alnum:]_]+\./ {prefix=$2}
    /^End / && $2==prefix {prefix=""}
    /^(Lemma|Theorem|Corollary|Example) / {
      print "Print Assumptions " unit "." prefix $2 "."
    }
  ' "$unit.v" >>AuditAssumptions.v
done
expected=$(grep -c '^Print Assumptions ' AuditAssumptions.v)
if [ "$jobs" = 1 ]; then
  cat AuditRequires.v AuditAssumptions.v >Audit.v
  coqc -q Audit.v > audit.log
else
  shard_count=$((jobs - 1))
  audits=$(python3 -B "$proofs/shard_audit.py" AuditRequires.v AuditAssumptions.v "$shard_count")
  make -rR -j "$jobs" -f "$proofs/parallel.mk" UNITS="$units" AUDITS="$audits" assumptions kernel
  : > audit.log
  for audit in $audits; do cat "$audit.log" >>audit.log; done
fi
grep -v "^Closed under the global context" audit.log || true
actual=$(grep -c '^Closed under the global context' audit.log || true)
if [ "$expected" != "$actual" ] || grep -q 'Axioms:' audit.log; then
  echo "Unexpected assumptions or unrecognized audit output" >&2
  exit 1
fi
if [ "$jobs" = 1 ]; then coqchk -silent $units; fi
echo "Passed $actual assumption checks and coqchk."
if [ "$#" = 1 ]; then echo "Verified input file: $1"; fi
if [ -n "$comparison" ]; then
  python3 -B "$proofs/../tests/compare.py" "$PWD" "$comparison"
fi
