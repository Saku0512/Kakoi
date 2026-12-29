"""Shared Rust/Coq judgments introduced by the Kakoi v0.4.0 workstreams.

The expectations below are source-level contracts.  Execution tests reuse the
same language features separately; this inventory pins checker verdicts,
stable codes and byte spans for the formally modelled subset.
"""

from scalar_cases import Case


CASES = (
    Case("v040-width-boundary", "Fixed-width integers",
         b"fn main(){print(i8(-128),u8(255));}", "accept",
         stdout=b"-128 255\n", exit_status=0),
    Case("v040-width-overflow", "Fixed-width integers",
         b"fn main(){print(u8(256));}", "reject",
         ((6, "ConstraintViolation", 19, 22),)),
    Case("v040-rational-arithmetic", "Exact rational arithmetic",
         b"fn main(){print(rational(1)/rational(3)+rational(1)/rational(6));}",
         "accept", stdout=b"1/2\n", exit_status=0),
    Case("v040-rational-zero-divisor", "Exact rational arithmetic",
         b"fn main(){print(rational(1)/rational(0));}", "reject",
         ((6, "ZeroDivisor", 27, 28),)),
    Case("v040-float-arithmetic", "Binary64 operations",
         b"fn main(){let x:float=0.5;print(2.0*x==1.0);}", "accept",
         stdout=b"true\n", exit_status=0),
    Case("v040-float-invalid-conversion", "Binary64 operations",
         b"fn main(){print(float(1));}", "reject",
         ((5, "WrongType", 22, 23),)),
    Case("v040-open-stride", "Open and strided ranges",
         b"fn main(){print(0 in int(0..2],1 in int(0..2],2 in int[0..4 step 2]);}",
         "accept", stdout=b"false true true\n", exit_status=0),
    Case("v040-stride-gap", "Open and strided ranges",
         b"fn main(){let x:int[0..6 step 2]=3;}", "reject",
         ((6, "ConstraintViolation", 14, 15),)),
    Case("v040-directional-policy", "Directional boundary policies",
         b"type Money is int[0..10000]{underflow=>0;overflow=>value/2;} ;"
         b"fn main(){print(Money(15000));}",
         "accept", stdout=b"7500\n", exit_status=0),
    Case("v040-invalid-correction", "Directional boundary policies",
         b"type Money is int[0..10000]{underflow=>0;overflow=>value/2;} ;"
         b"fn main(){print(Money(30000));}", "reject",
         ((6, "InvalidCorrection", 84, 89),)),
    Case("v040-array-access", "Array values and checked access",
         b"fn main(){let row:array<int>=[1];let grid:array<array<int>>=[[1]];"
         b"print(grid[0][0]>=1);}",
         "accept", stdout=b"true\n", exit_status=0),
    Case("v040-array-bounds", "Array values and checked access",
         b"fn main(){let a:array<int>=[1,2];print(a[2]);}", "reject",
         ((6, "ConstraintViolation", 40, 41),)),
    Case("v040-array-constraints", "Array constraints",
         b"type Row is array<int>[unique:true,sorted:asc,len:2];"
         b"fn main(){let a:Row=[1,2];print(a[1]);}",
         "accept", stdout=b"2\n", exit_status=0),
    Case("v040-array-duplicate", "Array constraints",
         b"type Row is array<int>[unique:true];fn main(){let a:Row=[1,1];}",
         "reject", ((6, "ConstraintViolation", 50, 51),)),
    Case("v040-composite-update", "Atomic composite writes",
         b"type Row is array<int>[unique:true,sorted:asc,len:2];"
         b"fn main(){let mut a:Row=[1,2];a=[2,3];print(a);}",
         "accept", stdout=b"[2, 3]\n", exit_status=0),
    Case("v040-composite-atomic-rejection", "Atomic composite writes",
         b"type Row is array<int>[unique:true,sorted:asc,len:2];"
         b"fn main(){let mut a:Row=[1,2];a=[2,2];}", "reject",
         ((6, "ConstraintViolation", 83, 84),)),
)

NAMES = tuple(row.name for row in CASES)
