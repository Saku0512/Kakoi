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
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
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
for unit in $units; do cp "$unit.v" "$scratch"/; done
python3 -B source_input.py "$@" > "$scratch/SourceAudit.v"
units="$units SourceAudit"
cd "$scratch"
coqc -v
: > Audit.v
for unit in $units; do
  if ! coqc -q "$unit.v"; then
    if [ "$unit" = SourceAudit ] && [ "$#" = 1 ]; then
      printf 'Cannot certify %s. See the diagnostic above.\n' "$1" >&2
    fi
    exit 1
  fi
  echo "Require $unit." >>Audit.v
  # Public results start in column one. These files use one level of modules.
  awk -v unit="$unit" '
    /^Module [[:alnum:]_]+\./ {prefix=$2}
    /^End / && $2==prefix {prefix=""}
    /^(Lemma|Theorem|Corollary|Example) / {
      print "Print Assumptions " unit "." prefix $2 "."
    }
  ' "$unit.v" >>Audit.v
done
coqc -q Audit.v > audit.log
grep -v "^Closed under the global context" audit.log || true
expected=$(grep -c '^Print Assumptions ' Audit.v)
actual=$(grep -c '^Closed under the global context' audit.log || true)
if [ "$expected" != "$actual" ] || grep -q 'Axioms:' audit.log; then
  echo "Unexpected assumptions or unrecognized audit output" >&2
  exit 1
fi
coqchk -silent $units
echo "Passed $actual assumption checks and coqchk."
if [ "$#" = 1 ]; then echo "Verified input file: $1"; fi
if [ -n "$comparison" ]; then
  python3 -B "$proofs/../tests/compare.py" "$PWD" "$comparison"
fi
