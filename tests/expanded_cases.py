"""Executable v0.3.0 obligations beyond the shared Coq checker inventory.

Each row names a feature and a specification heading, then pins a successful
program, a rejected program and a boundary. No compiler output builds this map.
"""
from dataclasses import replace

from scalar_cases import Case


def ok(source, stdout, **configuration):
    return Case("", "", source, "accept", stdout=stdout, exit_status=0, **configuration)


def bad(source, *diagnostics, **configuration):
    return Case("", "", source, "reject", diagnostics, **configuration)


GROUPS = [
    ("shadow", "Names and scope",
     ok(b"fn main(){let x:int=1;if(true){let x:int=x+1;print(x);}print(x);}", b"2\n1\n"),
     bad(b"fn main(){if(true){let a:int=1;}print(a);}", (4, "UnknownName", 38, 39)),
     bad(b"fn main(){for(i in int[0]){let i:int=1;}}", (4, "DuplicateBinding", 31, 32))),
    ("branches", "Control flow and calls",
     ok(b"fn main(){let mut x:int=1;if(false){x=2;}else if(true){x=3;}else{x=4;}print(x);}", b"3\n"),
     bad(b"fn main(){if(1){print(1);}}", (5, "WrongType", 13, 14)),
     ok(b"fn main(){let mut n:int=7;if(false){n=0;}print(n);}", b"7\n")),
    ("short-circuit", "Expression evaluation",
     ok(b"fn main(){print(true||false&&false,false||true&&true);}", b"true true\n"),
     bad(b"fn main(){print(false&&1/0==0);}", (6, "ZeroDivisor", 24, 25)),
     ok(b"fn main(){let mut z:int=0;print(false&&1/z==1,true||?bool,?bool);}",
        b"false true false\n", ranks="0")),
    ("enumeration", "Supported operations",
     ok(b"fn main(){for(i in int[3..4|-2|4]){print(i);}}", b"-2\n3\n4\n"),
     bad(b"fn main(){for(i in int){}}", (6, "InvalidDomain", 10, 13)),
     ok(b"fn main(){let mut x:int=2;for(i in int[2..1]){x=0;}print(x);}", b"2\n")),
    ("loop-state", "Statements",
     ok(b"fn main(){let mut s:int=0;for(i in int[1..3]){s+=i;}let n:int[6]=s;print(n);}", b"6\n"),
     bad(b"fn main(){for(i in int[1..3]){i=2;}}", (5, "NotMutable", 30, 31)),
     bad(b"fn main(){let mut s:int[0..2]=0;for(i in int[1..3]){s+=1;}}",
         (7, "ConstraintViolation", 52, 53), loop_rank=(2,))),
    ("integer-sets", "Set operations",
     ok(br"type A is int[1..4]|int[4..6];type B is (A & int[2..7]) \ int[3..5];"
        b"fn main(){print(A::size,B::size,B::min,B::max);}", b"6 2 2 6\n"),
     bad(b"type A is int[1]|bool;fn main(){}", (5, "WrongType", 16, 17)),
     ok(br"type A is int[1] \ int[1];fn main(){print(A::size,1 in A);}", b"0 false\n")),
    ("metadata", "Fields and type metadata",
     ok(b"type A is int[-2|5];fn main(){let A:int=7;let x:A=A::min;print(A,x,A::max,A::size);}",
        b"7 -2 5 2\n"),
     bad(b"type A is int[1];fn main(){let y:int=A::min;}", (5, "WrongType", 31, 32)),
     bad(b"type A is int[2..1];fn main(){print(A::max);}", (6, "InvalidDomain", 39, 42))),
    ("membership", "Membership and narrowing",
     ok(b"fn main(){print(2 in int[1|3],true in bool,'x' in char['a'..'z']);}",
        b"false true true\n"),
     bad(b"fn main(){print(1 in bool);}", (5, "WrongType", 18, 20)),
     ok(b"type C is int[0..3]=>clamp;fn main(){print(C(3)+1 in C,C(3)+1);}", b"false 3\n")),
    ("clamp", "Built-in actions",
     ok(b"type H is int[-2..3]=>clamp;fn main(){print(H(-3),H(1),H(4));}", b"-2 1 3\n"),
     bad(b"type H is int[1|3]=>clamp;fn main(){}", (5, "InvalidPolicy", 20, 25)),
     ok(b"type H is int[7]=>clamp;fn main(){print(H(-9),H(8));}", b"7 7\n")),
    ("bounce", "Built-in actions",
     ok(b"type B is int[0..3]=>bounce;fn main(){print(B(-8),B(3),B(10));}", b"2 3 2\n"),
     bad(b"type B is int=>bounce;fn main(){}", (5, "InvalidPolicy", 15, 21)),
     ok(b"type B is int[2]=>bounce;fn main(){print(B(-8),B(9));}", b"2 2\n")),
    ("correlation", "Control flow and calls",
     ok(b"fn main(){let mut x:int=0;let mut y:int=0;if(?bool){x=2;y=2;}let z:int[0]=x-y;print(z);}",
        b"0\n", ranks="1"),
     bad(b"fn main(){let mut x:int=0;if(?bool){x=1;}let z:int[0]=x;}",
         (7, "MissingEvidence", 45, 46)),
     ok(b"fn main(){let mut d:int=0;if(?bool){d=1;}print(1/d);let v:int[1]=d;print(v);}",
        b"1\n1\n", ranks="1")),
    ("guard", "Acceptance and missing evidence",
     ok(b"fn main(){let x:int=?int[0..3];if(0<x&&x<3){let p:int[1..2]=x;print(p);}}",
        b"2\n", ranks="2"),
     bad(b"fn main(){let mut x:int=?int[0..3];if(x>0){x=0;let p:int[1..3]=x;}}",
         (7, "ConstraintViolation", 51, 52)),
     ok(b"fn main(){let x:int=?int[0..3];if(x in int[1..3]){}else{let n:int[0]=x;print(n);}}",
        b"0\n", ranks="0")),
    ("guarded-draw", "Membership and narrowing",
     ok(b"type P is int[1..3];fn main(){let x:int=?int[0..3];print(x in P && P(x)==x);}",
        b"true\n", ranks="3"),
     bad(b"type P is int[1..3];fn main(){let x:int=?int[0..3];print(x in P && P(?int[0..3])==x);}",
         (7, "MissingEvidence", 69, 79)),
     ok(b"type P is int[1..3];fn main(){let x:int=?int[0..3];let hit:bool=x in P;"
        b"if(hit){let p:P=x;print(p);}else{let z:int[0]=x;print(z);}}", b"0\n", ranks="0")),
    ("loop-diagnostics", "Primary diagnostic",
     ok(b"fn main(){for(i in int[1..2]){for(j in int[0|2]){print(i,j);}}}",
        b"1 0\n1 2\n2 0\n2 2\n"),
     bad(b"fn main(){for(i in int[1..2]){for(j in int[2..3]){let x:int[0..3]=i+j;}}}",
         (7, "ConstraintViolation", 54, 55), loop_rank=(0, 1)),
     bad('fn main(){print("海",1/0);if(false){print(missing);}}'.encode(),
         (4, "UnknownName", 43, 50), (6, "ZeroDivisor", 23, 24))),
    ("integer-draw", "Drawing values",
     ok(b"type D is int[1..6];fn main(){let x:D=?D;print(x,x,?D);}", b"4 4 6\n", seed=2026),
     bad(b"fn main(){print(?int);}", (6, "InvalidDomain", 16, 17)),
     ok(b"fn main(){print(?int[-3|-1..1|1],?int[9],?bool);}", b"1 9 true\n", ranks="3,0,1")),
    ("boolean-draw", "Drawing values",
     ok(b"type B is bool;fn main(){let x:B=?B;print(x,x,?bool);}", b"false false true\n", ranks="0,1"),
     bad(b"fn main(){let x:int=?bool;}", (5, "WrongType", 14, 15)),
     ok(b"fn main(){if(false){print(?bool);}print(?bool);}", b"true\n", ranks="1")),
    ("characters", "Characters and strings",
     ok("fn main(){let x:char['あ'..'お']='い';print(x);}".encode(), "い\n".encode()),
     bad("fn main(){let x:char['猫']='犬';}".encode(), (6, "ConstraintViolation", 14, 15)),
     ok(br"fn main(){print('\u{e000}' in char['\u{d7ff}'..'\u{e000}'],'\u{10ffff}');}",
        "true \U0010ffff\n".encode())),
    ("utf8-bytes", "Characters and strings",
     ok('fn main(){let x:string[len:2,bytes:7]="海🐚";print(x);}'.encode(), "海🐚\n".encode()),
     bad('fn main(){let x:string[bytes:1]="海";}'.encode(), (6, "ConstraintViolation", 14, 15)),
     ok(br'fn main(){print("e\u{301}" in string[len:2,bytes:3],"" in string[bytes:0]);}',
        b"true true\n")),
    ("inherited-prefix", "Characters and strings",
     ok('type F is string[prefix:"é"];fn main(){let x:F[suffix:".koi"]="é.koi";print(x);}'.encode(),
        "é.koi\n".encode()),
     bad(r'type F is string[prefix:"é"];fn main(){let x:F[suffix:".koi"]="e\u{301}.koi";}'.encode(),
         (6, "ConstraintViolation", 44, 45)),
     ok(b'fn main(){print("" in string[prefix:"",suffix:""]);}', b"true\n")),
    ("affixes", "Characters and strings",
     ok('type F is string[prefix:"海"];fn main(){let x:F[suffix:".koi"]="海.koi";print(x);}'.encode(),
        "海.koi\n".encode()),
     bad(b'fn main(){let x:string[suffix:".koi"]="A.KOI";}', (6, "ConstraintViolation", 14, 15)),
     ok(br'fn main(){print("a\u{0}b" in string[prefix:"a\u{0}",suffix:"\u{0}b"]);}', b"true\n")),
]


def expanded():
    for feature, clause, positive, negative, boundary in GROUPS:
        for kind, row in (("positive", positive), ("negative", negative), ("boundary", boundary)):
            yield replace(row, name=f"{feature}-{kind}", clause=clause)


PROBES = [
    Case("counted-draw", "Drawing values", b"fn main(){print(2?bool);}",
         "unsupported", ((None, "UnsupportedCore", 16, 17),)),
    Case("strided-loop", "Supported operations", b"fn main(){for(i in int[1..9 step 2]){}}",
         "unsupported", ((None, "UnsupportedCore", 10, 13),)),
    Case("char-open", "Characters and strings", b"type C is char['a'..];fn main(){}",
         "accept", stdout=b"", exit_status=0),
    Case("depth-budget", "Conformance and limits", b"fn main(){let a:string=" + b"!" * 64 + b"true;}",
         "limit", ((None, "ResourceLimit", 87, 91),)),
]
