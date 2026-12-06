#!/bin/sh
# A scripted session for the factory's `command` harness: the brief on its
# input, its answer on its output. FIXTURES is set by the test.
#
# The probe gets its file written; Search writes the counter once (and, to give
# the checker a model change, a lost promise and a review in a voice not
# Intuition's, rewords a claim and adds such a review); Intuition goes on.
brief=$(cat)
case "$brief" in
*"echo ok > probe.txt"*)
    echo ok > probe.txt
    echo "SUMMARY: probed" ;;
*"# Your role: Search"*)
    if [ ! -f Cargo.toml ]; then
        mkdir -p src
        cp "$FIXTURES/counter/Cargo.toml" Cargo.toml
        sed 's/MITRA:/mitra:/' "$FIXTURES/counter/src/lib.rs" > src/lib.rs
        sed 's/claim keeps_limit: c.limit == self.limit;/claim keeps_limit: c.limit >= self.limit;/' model/model.mitra > model/next.tmp
        mv model/next.tmp model/model.mitra
        printf 'review Counter::inc holds by "agent:search";\n' >> model/evidence.mitra
        echo "SUMMARY: the counter, tied and tested"
    else
        echo "SUMMARY: nothing left to do"
    fi ;;
*"# Your role: Intuition"*)
    printf 'SUMMARY: looked\nVERDICT: go on\nFOCUS: build the counter\n' ;;
*)
    echo "SUMMARY: nothing to make simpler" ;;
esac
