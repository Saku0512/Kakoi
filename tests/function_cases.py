"""Independent function judgments for the CLI and shared checker comparison."""
from scalar_cases import Case

CALLS = "Control flow and calls"
IDENTITY = b"fn id(x:int)->int{return x;}"
SHARED = (
    Case("fn-forward", CALLS,
         b"fn main(){print(sub(sub(11,4),2));}fn sub(a:int,b:int)->int{return a-b;}",
         "accept", stdout=b"5\n", exit_status=0),
    Case("fn-mutual", CALLS,
         b"fn even(x:int)->bool{if(x==0){return true;}return odd(x-1);}"
         b"fn main(){print(even(6),even(5));}"
         b"fn odd(x:int)->bool{if(x==0){return false;}return even(x-1);}",
         "accept", stdout=b"true false\n", exit_status=0),
    Case("fn-loop-return", CALLS,
         b"fn first(n:int)->int{for(i in int[1..5]){if(i>=n){return i;}}return 0;}"
         b"fn main(){print(first(3),first(6));}", "accept", stdout=b"3 0\n", exit_status=0),
    Case("fn-argument-order", "Statements",
         b"fn log(n:int)->int{print(n);return n;}fn show(a:int,b:int){print(a,b);}"
         b"fn main(){show(log(2),log(3));}", "accept", stdout=b"2\n3\n2 3\n", exit_status=0),
    Case("fn-wrap", "Built-in actions",
         b"type H is int[0..23]=>wrap;fn next(x:H)->H{return x+1;}"
         b"fn main(){let mut h:H=23;print(base(h+1),next(h),h+1 in H,h+1==24);}",
         "accept", stdout=b"24 0 false true\n", exit_status=0),
    Case("fn-recursive-sum", CALLS,
         b"fn sum(n:int)->int{if(n==0){return 0;}return n+sum(n-1);}"
         b"fn main(){print(sum(4));}", "accept", stdout=b"10\n", exit_status=0),
    Case("fn-short-call", "Order and effects",
         b"fn side()->bool{print(99);return true;}"
         b"fn main(){print(false && side(),true || side());}",
         "accept", stdout=b"false true\n", exit_status=0),
    Case("fn-string-result", CALLS,
         b'fn id(x:string)->string{return x;}fn main(){print(id("A")=="A");}',
         "accept", stdout=b"true\n", exit_status=0),
    Case("fn-nested-return", CALLS,
         b"fn find()->int{for(i in int[1..2]){for(j in int[2..3]){if(i==2){return i+j;}}}"
         b"return 0;}fn main(){print(find());}", "accept", stdout=b"4\n", exit_status=0),
    Case("fn-arity-short", CALLS, b"fn f(x:int){print(x);}fn main(){f();}",
         "reject", ((5, "WrongArity", 32, 33),)),
    Case("fn-missing-return", "Names and scope",
         b"fn bad(x:int)->int{if(x>0){return x;}}fn main(){}",
         "reject", ((7, "MissingReturn", 37, 38),)),
    Case("fn-arity", CALLS, b"fn f(x:int){print(x);}fn main(){f(1,2);}",
         "reject", ((5, "WrongArity", 32, 33),)),
    Case("fn-declarations", "Source and execution", IDENTITY, "accept", mode="fragment"),
    Case("fn-missing-main", "Source and execution", IDENTITY, "reject",
         ((4, "InvalidEntry", 28, 28),)),
)

# Execution evidence only. The shared checker reports no runtime traces,
# optimization behavior, timing, seed sequence or injected choice ranks.
DRAW = (b"fn take(n:int)->int{print(n);return n+?int[0..9];}"
        b"fn pair(a:int,b:int){print(a,b);}"
        b"fn main(){pair(take(10),take(20));print(?bool);}")
EXECUTION = (
    Case("fn-recursive-ranks", "Order and effects",
         b"fn step(n:int)->int{if(n==0){return ?int[0..9];}"
         b"let x:int=?int[0..9];return x+10*step(n-1);}"
         b"fn main(){print(step(2),?bool);}", "accept",
         stdout=b"731 false\n", exit_status=0, ranks="1,3,7,0"),
    Case("fn-ranks", "Order and effects", DRAW, "accept",
         stdout=b"10\n20\n13 27\ntrue\n", exit_status=0, ranks="3,7,1"),
    Case("fn-seeded", "Drawing values",
         b"fn roll()->int{return ?int[1..6];}fn main(){print(roll(),roll());}",
         "accept", stdout=b"4 6\n", exit_status=0, seed=2026),
    Case("fn-first-rank", CALLS,
         b"fn first()->int{for(i in int[7..100000000000000000000]){return i;}}"
         b"fn main(){print(first());}", "accept", stdout=b"7\n", exit_status=0),
    Case("fn-empty-singleton", CALLS,
         b"fn only()->int{for(i in int[1..0]){return i;}for(j in int[42]){return j;}}"
         b"fn main(){print(only());}", "accept", stdout=b"42\n", exit_status=0),
)
