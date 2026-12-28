From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.
Require Import Schema SourceTypes Values Aggregates Models Expressions Declarations Modules Attack ModuleTests.
Example wide_domain : Modules.typeCheck 120
  "type Port is int[1..65535];fn main(){let p:Port=65535;print(p,Port::size);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example wide_loop : Modules.typeCheck 120
  "fn main(){for(i in int[0..99999999999999999999]){let x:int=i+1;print(x);}}" = true.
Proof. vm_compute. reflexivity. Qed.
Example run129 : runSource
  "fn main(){let mut n:int=0;for(i in int[1..129]){let copy:int=i;n+=copy;}print(n);}" (fun _ => 0) 4000 =
  Some (Some Unit,[[Int 8385]]).
Proof. vm_compute. reflexivity. Qed.
Example empty_loop : trace
  "type Empty is int[1..2] & int[3..4];fn main(){for(i in Empty){print(i);}print(Empty::size);}" =
  Some (Some Unit,[[Int 0]]).
Proof. vm_compute. reflexivity. Qed.
Example bad_empty_loop : rejects "fn main(){for(i in int[2..1]){print(i+false);}}" = true.
Proof. vm_compute. reflexivity. Qed.
Example wide_metadata : trace
  "type Full is u64;fn main(){print(Full::min,Full::max,Full::size,?Full);}" =
  Some (Some Unit,[[Int 0;Int 18446744073709551615;Int 18446744073709551616;Int 0]]).
Proof. vm_compute. reflexivity. Qed.
Example intervals : trace
  "type A is int[-1..4 step 2 | 9];type B is int(-3..4];type C is A | B;
   fn main(){for(x in C){print(x);}}" =
   Some (Some Unit,[[Int (-2)];[Int (-1)];[Int 0];[Int 1];[Int 2];[Int 3];[Int 4];[Int 9]]).
Proof. vm_compute. reflexivity. Qed.
Example forward_type : trace
  "fn main(){let a:T=1;print(a);}type T is Later;type Later is u8;" = Some (Some Unit,[[Int 1]]).
Proof. vm_compute. reflexivity. Qed.
Example cycle : rejects "type A is B;type B is A;fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example width_error : rejects "fn main(){print(u8(256));}" = true.
Proof. vm_compute. reflexivity. Qed.
Example array_grid : trace
  "fn main(){let row:array<int>=[1];let grid:array<array<int>>=[[1]];print(grid[0][0]>=1);}" =
   Some (Some Unit,[[Truth true]]).
Proof. vm_compute. reflexivity. Qed.
Example row_constraint : trace
  "type Row is array<int>[unique:true,sorted:asc,len:2];fn main(){let a:Row=[1,2];print(a[1]);}" =
  Some (Some Unit,[[Int 2]]).
Proof. vm_compute. reflexivity. Qed.
Example duplicate_elements : rejects
  "type Row is array<int>[unique:true];fn main(){let a:Row=[1,1];}" = true.
Proof. vm_compute. reflexivity. Qed.
Example struct_fields : trace
  "type Box is struct{value:int;flag:bool;};fn main(){let box:Box={value:3,flag:true};print(box.value,box.flag);}" =
  Some (Some Unit,[[Int 3;Truth true]]).
Proof. vm_compute. reflexivity. Qed.
Example enum_names : trace
  "type Status is enum{ok,failed,};fn main(){let original:Status=Status.ok;let Status:struct{ok:int;}={ok:7};print(Status.ok,Status::size);}" =
  Some (Some Unit,[[Int 7;Int 2]]).
Proof. vm_compute. reflexivity. Qed.
Example nested_draw : trace
  "fn main(){print((?array<int[7]>[len:1])[0],(3?bool)[2]);}" =
  Some (Some Unit,[[Int 7;Truth false]]).
Proof. vm_compute. reflexivity. Qed.
Example string_requirements : trace
  "type Digit is char['0'..'9'];type Pin is string[len:2,chars:Digit];fn main(){print(Pin::size,(?Pin)[1]);}" =
  Some (Some Unit,[[Int 100;Rune 48]]).
Proof. vm_compute. reflexivity. Qed.
Example text_rules : trace
  "type Code is string[pattern:/^[A-Z]{2}$/,prefix:""A"",suffix:""Z"",contains:""A"",bytes:2,lex:""AA""..""ZZ""];
   fn main(){let name:Code=""AZ"";print(name);}" = Some (Some Unit,[[Str [65;90]]]).
Proof. vm_compute. reflexivity. Qed.
Example predicate_even : trace
  "type Evens is int[0..10] where { value%2==0 };fn main(){print(Evens::size,3 in Evens);}" =
  Some (Some Unit,[[Int 6; Truth false]]).
Proof. vm_compute. reflexivity. Qed.
Example correction : trace
  "type Money is int[0..10000]{underflow=>0;overflow=>value/2;};
   fn main(){print(Money(15000));}" = Some (Some Unit,[[Int 7500]]).
Proof. vm_compute. reflexivity. Qed.
Example correction_failed : rejects
  "type Money is int[0..10000]{underflow=>0;overflow=>value/2;};fn main(){print(Money(30000));}" = true.
Proof. vm_compute. reflexivity. Qed.
Example reset_fraction : trace
  "type Rate is rational[0..1]=>respawn(2/4);fn main(){print(Rate(rational(2)));}" =
  Some (Some Unit,[[Ratio (Q2Qc (1#2))]]).
Proof. vm_compute. repeat first [reflexivity | solve [apply Qc_decomp;reflexivity] | progress f_equal]. Qed.
Example real_math : trace
  "fn main(){let x:float=0.5;print(2.0*x==1.0,rational(2)/rational(3));}" =
  Some (Some Unit,[[Truth true;Ratio (Q2Qc (2#3))]]).
Proof. vm_compute. repeat first [reflexivity | solve [apply Qc_decomp;reflexivity] | progress f_equal]. Qed.
Example probability_dice : trace
  "type Dice is int[1..6];fn main(){print(odds{?Dice+?Dice==7},odds{let x:Dice=?Dice;x+x==7});}" =
  Some (Some Unit,[[Ratio (Q2Qc (1#6));Ratio 0%Qc]]).
Proof. vm_compute. repeat first [reflexivity | solve [apply Qc_decomp;reflexivity] | progress f_equal]. Qed.
Example probability_enum : trace
  "type R is enum{N @weight(70),R @weight(25),L @weight(5)};
   fn main(){print(odds{?R==R.L},R::size);}" =
  Some (Some Unit,[[Ratio (Q2Qc (1#20));Int 3]]).
Proof. vm_compute. repeat first [reflexivity | solve [apply Qc_decomp;reflexivity] | progress f_equal]. Qed.
Example probability_once : trace
  "type Once is int[0..1] @uses(1);fn main(){print(odds{let x:Once=?Once;?bool && x==1});}" =
  Some (Some Unit,[[Ratio (Q2Qc (1#4))]]).
Proof. vm_compute. repeat first [reflexivity | solve [apply Qc_decomp;reflexivity] | progress f_equal]. Qed.
Example probability_overdraw : rejects
  "type Once is int[0..1] @uses(1);fn main(){print(odds{let x:Once=?Once;x==0 || x==1});}" = true.
Proof. vm_compute. reflexivity. Qed.
Example probability_timer : rejects
  "type Timed is int[0..1] @expires(1s);fn main(){print(odds{let x:Timed=?Timed;x==1});}" = true.
Proof. vm_compute. reflexivity. Qed.
Definition pet :=
  "type Egg is int[0..9]{overflow=>evolve(Chicken);};
   type Chicken is int[10..99]{underflow=>evolve(Egg);overflow=>evolve(Phoenix);};
   type Phoenix is int[100..999]{underflow=>evolve(Chicken);overflow=>clamp;};
   family Pet is Egg|Chicken|Phoenix;
   fn main(){let mut pet:Pet=Egg(0);pet+=15;print(typeof(pet));pet+=100;print(typeof(pet));
             pet-=110;print(typeof(pet));}".
Example pet_trace : trace pet =
  Some (Some Unit,[[Str (asciiCodes "Chicken")];[Str (asciiCodes "Phoenix")];[Str (asciiCodes "Egg")]]).
Proof. vm_compute. reflexivity. Qed.
Theorem pet_safe : Modules.fileSafe 120 pet.
Proof. apply Modules.typecheck_sound. vm_compute. reflexivity. Qed.
Example prefix_only : runSource
  "fn main(){for(i in int[0..99999999999999999999]){print(i);}}" (fun _ => 0) 165 =
  Some (None,[[Int 0];[Int 1];[Int 2];[Int 3];[Int 4];[Int 5];[Int 6];[Int 7];[Int 8];[Int 9];[Int 10];[Int 11];[Int 12];[Int 13];[Int 14]]).
Proof. vm_compute. reflexivity. Qed.
Example move_ok : trace
  "type Ticket is string @uses(1);fn main(){let a:Ticket=""A"";let b:Ticket=a;print(b);}" =
  Some (Some Unit,[[Str [65]]]).
Proof. vm_compute. reflexivity. Qed.
Example after_move : rejects
  "type Ticket is string @uses(1);fn main(){let a:Ticket=""A"";let b:Ticket=a;print(a);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example read_limit : rejects
  "type Ticket is string @uses(1);fn main(){let a:Ticket=""A"";print(a);print(a);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example local_limit : trace
  "type Once is int @uses(1);fn main(){for(i in int[1..2]){let x:Once=1;print(x);}}" =
  Some (Some Unit,[[Int 1];[Int 1]]).
Proof. vm_compute. reflexivity. Qed.
Example loop_limit : rejects
  "type Once is int @uses(1);fn main(){let x:Once=1;for(i in int[1..2]){print(x);}}" = true.
Proof. vm_compute. reflexivity. Qed.
Example die_ok : trace
  "type Fuse is int[0..1]{underflow=>die;} @writes(1);fn main(){let mut x:Fuse=0;x-=1;print(5);}" =
  Some (Some Unit,[[Int 5]]).
Proof. vm_compute. reflexivity. Qed.
Example die_dead : rejects
  "type Fuse is int[0..1]{underflow=>die;} @writes(1);fn main(){let mut x:Fuse=0;x-=1;print(x);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example die_locked : rejects
  "type Fuse is int[0..1]{underflow=>die;} @writes(0);fn main(){let mut x:Fuse=0;x-=1;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example random_draws : runSource
  "type D is int[1..6]=>random;fn f(x:int)->D{return x;}
   fn main(){print(f(3),f(0),?D);}" (fun i => i) 150 =
  Some (Some Unit,[[Int 3;Int 1;Int 2]]).
Proof. vm_compute. reflexivity. Qed.
Example narrowing : trace
  "type Port is int[1..65535];fn f(x:int){if(x in Port){let p:Port=x;print(p);}}
   fn main(){f(65535);f(0);}" = Some (Some Unit,[[Int 65535]]).
Proof. vm_compute. reflexivity. Qed.
Example compare_narrowing : trace
  "type Small is int[0..5];fn f(x:u8){if(5>=x){let s:Small=x;print(s);}}
   fn main(){f(1);f(8);}" = Some (Some Unit,[[Int 1]]).
Proof. vm_compute. reflexivity. Qed.
Example interval_inference : trace
  "fn f(a:int[1..10],b:int[5..20]){let s:int[6..30]=a+b;let p:int[5..200]=a*b;print(s,p);}
   fn main(){f(10,20);}" = Some (Some Unit,[[Int 30;Int 200]]).
Proof. vm_compute. reflexivity. Qed.
Example transfer_return : trace
  "type Pass is int @uses(1);fn identity(x:Pass)->Pass{return (x);}
   fn main(){let a:Pass=identity(Pass(7));print(a);}" = Some (Some Unit,[[Int 7]]).
Proof. vm_compute. reflexivity. Qed.
Example transfer_arg : trace
  "type Pass is int @uses(1);fn identity(x:Pass)->Pass{return (x);}
   fn main(){let x:Pass=7;let a:int=base(identity(x));print(a);}" = Some (Some Unit,[[Int 7]]).
Proof. vm_compute. reflexivity. Qed.
Example after_arg : rejects
  "type Pass is int @uses(1);fn identity(x:Pass)->Pass{return (x);}
   fn main(){let x:Pass=7;let a:int=base(identity(x));print(x);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example derive_unread : Modules.typeCheck 120
  "type Pass is int @uses(1);fn derive(x:Pass)->Pass{return x+0;}
   fn main(){let b:Pass=derive(Pass(8));}" = true.
Proof. vm_compute. reflexivity. Qed.
Example derive_declared_budget : Modules.typeCheck 120
  "type Pass is int @uses(1);fn derive(x:Pass)->Pass{return x+0;}
   fn main(){let b:Pass=derive(Pass(8));print(b);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example select_unread : Modules.typeCheck 120
  "type Pass is int @uses(1);type BoxedPass is struct{item:Pass;};
   fn select(box:BoxedPass)->Pass{return box.item;}
   fn main(){let c:Pass=select({item:9});}" = true.
Proof. vm_compute. reflexivity. Qed.
Example select_declared_budget : Modules.typeCheck 120
  "type Pass is int @uses(1);type BoxedPass is struct{item:Pass;};
   fn select(box:BoxedPass)->Pass{return box.item;}
   fn main(){let c:Pass=select({item:9});print(c);}" = true.
Proof. vm_compute. reflexivity. Qed.
