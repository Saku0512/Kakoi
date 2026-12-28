# Run only in the fresh scratch directory prepared by check.sh.
include dependencies.mk

.PHONY: objects assumptions kernel
objects: $(patsubst %.v,%.vo,$(wildcard *.v))

%.vo: %.v
	coqc -q "$*.v"

# Independent, read-only consumers of the completed proof objects.
AUDITS ?= Audit
assumptions: $(addsuffix .log,$(AUDITS))

%.log: %.v
	coqc -q "$*.v" > "$@"

kernel:
	coqchk -silent $(UNITS)
