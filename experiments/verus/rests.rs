// Verus trial 4: rests, sets of takings, `smallest` and `all_of` of
// judgement.rs.
//
// The crate computes on `BTreeSet`, whose code Verus cannot read. So the
// two functions are written here as what they mean on Verus's sets, and
// what is proved is that meaning: that keeping only the smallest rests
// never changes what follows from the takings.
use vstd::prelude::*;

verus! {

// A taking, by its number.
pub type Rest = Set<nat>;

// `smallest`: every rest that holds another goes.
pub open spec fn smallest(rs: ISet<Rest>) -> ISet<Rest> {
    rs.filter(|r: Rest| forall|s: Rest| rs.contains(s) && #[trigger] s.subset_of(r) ==> s == r)
}

// `rs` says yes when every taking of one of its rests is believed.
pub open spec fn follows(rs: ISet<Rest>, believed: spec_fn(nat) -> bool) -> bool {
    exists|r: Rest| #[trigger] rs.contains(r) && forall|t: nat| r.contains(t) ==> believed(t)
}

// Below every rest there is a smallest one.
proof fn below(rs: ISet<Rest>, r: Rest) -> (s: Rest)
    requires rs.contains(r),
    ensures smallest(rs).contains(s), s.subset_of(r),
    decreases r.len(),
{
    if smallest(rs).contains(r) { r } else {
        let t = choose|t: Rest| rs.contains(t) && #[trigger] t.subset_of(r) && t != r;
        vstd::set_lib::lemma_len_subset(t, r);
        if t.len() == r.len() {
            vstd::set_lib::lemma_subset_equality(t, r);
        }
        let s = below(rs, t);
        assert(s.subset_of(r));
        s
    }
}

// No rest kept holds another; and what follows is the same.
proof fn smallest_holds(rs: ISet<Rest>, believed: spec_fn(nat) -> bool)
    ensures
        forall|r: Rest, s: Rest| smallest(rs).contains(r) && smallest(rs).contains(s) && #[trigger] s.subset_of(r) ==> s == r,
        follows(rs, believed) == follows(smallest(rs), believed),
{
    if follows(rs, believed) {
        let r = choose|r: Rest| #[trigger] rs.contains(r) && forall|t: nat| r.contains(t) ==> believed(t);
        let s = below(rs, r);
        assert(smallest(rs).contains(s));
    }
}

// The code's shortcut: a rest kept within `r` has its least taking in
// `r`, so it is enough to look among those whose least taking is in `r`.
proof fn least_is_enough(s: Rest, r: Rest, least: nat)
    requires s.contains(least), s.subset_of(r),
    ensures r.contains(least),
{
}

// `all_of`: every way to have all the sides, one rest of each, together.
pub open spec fn all_of(sides: Seq<ISet<Rest>>) -> ISet<Rest>
    decreases sides.len(),
{
    if sides.len() == 0 { iset![Set::<nat>::empty()] } else {
        let before = all_of(sides.drop_last());
        ISet::new(|w: Rest| exists|b: Rest, s: Rest| before.contains(b) && sides.last().contains(s) && w == #[trigger] b.union(s))
    }
}

// Modus ponens says yes exactly when every premise does. So it is sound
// (it never says yes when a premise does not), and it misses nothing.
proof fn all_of_holds(sides: Seq<ISet<Rest>>, believed: spec_fn(nat) -> bool)
    ensures follows(all_of(sides), believed) == (forall|i: int| 0 <= i < sides.len() ==> follows(#[trigger] sides[i], believed)),
    decreases sides.len(),
{
    if sides.len() == 0 {
        assert(all_of(sides).contains(Set::<nat>::empty()));
    } else {
        let before = sides.drop_last();
        all_of_holds(before, believed);
        if follows(all_of(sides), believed) {
            let w = choose|w: Rest| #[trigger] all_of(sides).contains(w) && forall|t: nat| w.contains(t) ==> believed(t);
            let (b, s) = choose|b: Rest, s: Rest| all_of(before).contains(b) && sides.last().contains(s) && w == #[trigger] b.union(s);
            assert forall|t: nat| b.contains(t) implies believed(t) by { assert(w.contains(t)); }
            assert forall|t: nat| s.contains(t) implies believed(t) by { assert(w.contains(t)); }
            assert(follows(all_of(before), believed));
            assert(follows(sides.last(), believed));
            assert forall|i: int| 0 <= i < sides.len() implies follows(#[trigger] sides[i], believed) by {
                if i < before.len() { assert(before[i] == sides[i]); }
            }
        }
        if forall|i: int| 0 <= i < sides.len() ==> follows(#[trigger] sides[i], believed) {
            assert forall|i: int| 0 <= i < before.len() implies follows(#[trigger] before[i], believed) by { assert(before[i] == sides[i]); }
            assert(follows(sides[sides.len() - 1], believed));
            let b = choose|b: Rest| #[trigger] all_of(before).contains(b) && forall|t: nat| b.contains(t) ==> believed(t);
            let s = choose|s: Rest| #[trigger] sides.last().contains(s) && forall|t: nat| s.contains(t) ==> believed(t);
            assert(all_of(sides).contains(b.union(s)));
        }
    }
}

// judgement::ponens::nothing_from_nothing and tollens'.
proof fn nothing_from_nothing(sides: Seq<ISet<Rest>>, i: int)
    requires 0 <= i < sides.len(), sides[i] == ISet::<Rest>::empty(),
    ensures all_of(sides) == ISet::<Rest>::empty(),
    decreases sides.len(),
{
    let before = sides.drop_last();
    if i < before.len() {
        assert(before[i] == sides[i]);
        nothing_from_nothing(before, i);
    }
    assert(all_of(sides) =~= ISet::<Rest>::empty());
}

fn main() {}

} // verus!
