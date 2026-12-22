# Run only in the fresh scratch directory prepared by check.sh.
include dependencies.mk

.PHONY: objects assumptions kernel
objects: $(patsubst %.v,%.vo,$(wildcard *.v))

%.vo: %.v
	coqc -q "$*.v"

# Independent, read-only consumers of the completed proof objects.
assumptions:
	coqc -q Audit.v > audit.log

kernel:
	coqchk -silent $(UNITS)
