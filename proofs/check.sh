#!/bin/sh
# Run from any directory. Keep all generated proof objects in a fresh directory.
set -eu
cd "$(dirname "$0")"
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
cp Kakoi.v "$scratch"/
cd "$scratch"
coqc -v
coqc -q Kakoi.v
cat > Audit.v <<'END'
Require Import Kakoi.
Print Assumptions bind_safe.
Print Assumptions finish_safe.
Print Assumptions store_update.
Print Assumptions live_lookup.
Print Assumptions calc_safe.
Print Assumptions select_safe.
Print Assumptions prepend_safe.
Print Assumptions expression_safety.
Print Assumptions guarded_strict.
Print Assumptions no_silent_retag.
Print Assumptions no_mixed_arithmetic.
Print Assumptions charge_exact.
Print Assumptions charge_denied.
Print Assumptions unchanged.
Print Assumptions charge_le.
Print Assumptions step_safety.
Print Assumptions progress.
Print Assumptions preservation.
Print Assumptions reachable_invariant.
Print Assumptions stored_valid.
Print Assumptions type_safety.
Print Assumptions from_empty.
Print Assumptions Intervals.wrap_range.
Print Assumptions Intervals.clamp_range.
Print Assumptions Intervals.bounce_range.
Print Assumptions Intervals.valid_interval.
Print Assumptions Intervals.correction_admissible.
Print Assumptions Intervals.repair_total.
Print Assumptions Intervals.builtins_total.
Print Assumptions Intervals.plus_image.
Print Assumptions Intervals.strict_range.
Print Assumptions Intervals.clock_typed.
Print Assumptions Intervals.pending_24.
Print Assumptions Intervals.clock_runs.
Print Assumptions move_exclusive.
Print Assumptions guard_success.
Print Assumptions deadline_equality.
Print Assumptions unchecked_access.
Print Assumptions unchecked_strict.
Print Assumptions bad_repair.
Print Assumptions masked_read.
Print Assumptions Families.commit_safe.
Print Assumptions Families.route_safe.
Print Assumptions Families.unique_tag.
Print Assumptions compose_steps.
Print Assumptions transfer.
Print Assumptions terminal_status.
Print Assumptions terminal_step.
Print Assumptions no_revival.
Print Assumptions one_debit.
Print Assumptions conservation.
Print Assumptions no_overdraft.
Print Assumptions Source.join_sound.
Print Assumptions Source.inference_sound.
Print Assumptions Source.names_sound.
Print Assumptions Source.adjust_sound.
Print Assumptions Source.assignment_safe.
Print Assumptions Source.source_safety.
Print Assumptions Source.prefix_safe.
Print Assumptions Source.example_legal.
Print Assumptions Source.example_valid.
Print Assumptions Source.ticks_checked.
Print Assumptions Source.ticks_safe.
Print Assumptions Source.ticks_result.
Print Assumptions Source.strict_overflow.
Print Assumptions Source.distinct_names.
Print Assumptions Source.explicit_conversion.
END
coqc -q Audit.v > audit.log
cat audit.log
expected=$(grep -c '^Print Assumptions ' Audit.v)
actual=$(grep -c '^Closed under the global context' audit.log || true)
if [ "$expected" != "$actual" ] || grep -q 'Axioms:' audit.log; then
  echo "Unexpected assumptions or unrecognized audit output" >&2
  exit 1
fi
coqchk -silent Kakoi
echo "Passed $actual assumption checks and coqchk."
