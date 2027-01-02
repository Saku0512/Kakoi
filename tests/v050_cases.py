"""Shared v0.5.0 judgments and explicit Rust/Coq checker boundaries."""

from scalar_cases import Case


MATCHING = (
    Case("v050-set", "Set operations",
         b"type D is int[1|3];fn main(){print(D::size,2 in D);}",
         "accept", stdout=b"2 false\n", exit_status=0),
    Case("v050-draw", "Drawing values",
         b"type D is int[1..3];fn main(){let x:D=?D;print(x);}",
         "accept", stdout=b"1\n", exit_status=0, ranks="0"),
    Case("v050-odds", "Exact probability",
         b"fn main(){print(odds{?int[1..6]+?int[1..6]==7});}",
         "accept", stdout=b"1/6\n", exit_status=0),
    Case("v050-random-replacement", "Built-in actions",
         b"type D is int[1..2]=>random;fn main(){print(D(9));}",
         "accept", stdout=b"1\n", exit_status=0, ranks="0"),
    Case("v050-family-route", "Type transitions",
         b"type A is int[0..9]{overflow=>evolve(B);};"
         b"type B is int[10..19]{underflow=>evolve(A);};"
         b"family F is A|B;fn main(){let x:F=A(0);print(typeof(x));}",
         "accept", stdout=b"A\n", exit_status=0),
    Case("v050-optimized-pure", "Native optimization",
         b"fn main(){let x:int=2+3;print(x,x+0);}",
         "accept", stdout=b"5 5\n", exit_status=0),
    Case("v050-optimized-draw", "Native optimization",
         b"fn main(){let x:int=?int[1..2];print(x+0);}",
         "accept", stdout=b"1\n", exit_status=0, ranks="0"),
)

# Coq's source checker accepts the known cycle and reports the older
# InvalidOperation code for unequal origins. Its independent family semantics
# still proves the cycle fails before commit (SyntaxExamples.v).
BOUNDARIES = (
    Case("v050-transition-cycle", "Type transitions",
         b"type A is int[0]{overflow=>evolve(B);};"
         b"type B is int[1]{overflow=>evolve(A);};"
         b"family F is A|B;fn main(){let mut a:F=A(0);a+=2;}",
         "reject", ((6, "InvalidCorrection", 121, 122),)),
    Case("v050-origin-code", "Type transitions",
         b"type A is int[0]{overflow=>evolve(B);};"
         b"type B is int[1]{overflow=>evolve(A);};"
         b"family F is A|B;fn main(){let a:F=A(0);let b:F=B(1);let c:F=a+b;}",
         "reject", ((7, "InvalidOrigin", 139, 140),)),
)

NAMES = tuple(row.name for row in MATCHING)
