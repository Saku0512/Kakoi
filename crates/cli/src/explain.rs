//! Offline help for the compiler's stable codes. Examples are complete inputs.
use kakoi_core::DiagnosticCode;
use std::io::{self, Write};

pub struct Entry {
    reason: &'static str,
    example: &'static str,
    pub hint: &'static str,
}

pub fn source(code: DiagnosticCode) -> Entry {
    use DiagnosticCode::*;
    let (reason, example, hint) = match code {
        InvalidEncoding => (
            "The input contains invalid UTF-8. Save the entire file as UTF-8, including comments.",
            r#"fn main(){print("海");}"#,
            "コメントを含め、ファイル全体を UTF-8 で保存してください。",
        ),
        InvalidToken => (
            "The scanner could not read a token. Close comments and quotes and use a supported escape.",
            r#"fn main(){print("\u{6d77}");}"#,
            "引用符やコメントの閉じ忘れ、エスケープ表記を確認してください。",
        ),
        SyntaxError => (
            "The tokens do not form a complete program. Check delimiters and terminate statements with a semicolon.",
            "fn main(){let n:int=1;print(n);}",
            "括弧の対応と文末のセミコロンを確認してください。",
        ),
        MissingType => (
            "Every binding must declare its destination type between the name and '='. Add ': Type' to the declaration.",
            "fn main(){let n:int=1;print(n);}",
            "束縛名と = の間に「: 型」を追加してください。",
        ),
        ObsoleteSyntax => (
            "The 'var' binding syntax was removed. Declare a mutable binding with 'let mut name: Type = value;'.",
            "fn main(){let mut n:int=1;n=2;print(n);}",
            "var を let mut に書き換えてください。",
        ),
        UnsupportedExtension => (
            "A requested extension is unavailable. Exact odds is supported; check whether this compiler supports the feature you requested. Use a single draw when you only need one sample.",
            "fn main(){print(?bool);}",
            "この版では拡張機能を有効にできません。対応する基本機能で書き直してください。",
        ),
        DuplicateBinding => (
            "A name is already in use in this scope. Rename the second declaration or assign to an existing variable.",
            "fn main(){let mut x:int=1;x=2;print(x);}",
            "同じスコープ内では別の名前を使うか、宣言済みの変数に代入してください。",
        ),
        InvalidEntry => (
            "An executable needs one main function without parameters and with a void result.",
            "fn main(){print(1);}",
            "引数なしで値を返さない fn main() を一つ定義してください。",
        ),
        UnknownType => (
            "The requested type is not defined. Check the spelling or declare the type at module scope.",
            "type Day is int[1..7];fn main(){let d:Day=1;}",
            "型名の綴りとモジュール内の型宣言を確認してください。",
        ),
        UnknownName => (
            "A value or callee is not in scope. Check the spelling and declare local bindings before use.",
            "fn main(){let total:int=3;print(total);}",
            "名前の綴りを確認し、使う前に同じスコープか外側で宣言してください。",
        ),
        DependencyCycle => (
            "A type depends on itself through one or more declarations. End the chain at a concrete base type.",
            "type A is int;type B is A;fn main(){let x:B=1;}",
            "型の参照が循環しないよう、参照先の一つを基本型に変更してください。",
        ),
        InvalidDeclaration => (
            "A declaration is invalid for its base type. Use a compatible constraint and specify each condition only once.",
            r#"fn main(){let s:string[len:1]="海";}"#,
            "基本型に合う制約を選び、同じ条件名を重複させないでください。",
        ),
        WrongArity => (
            "A function, constructor or conversion received the wrong number of arguments. Match the declared parameter list; constructors and conversions take one expression.",
            "type T is int;fn main(){print(T(1));}",
            "関数には宣言された個数の引数を、コンストラクタや変換には引数を一つ渡してください。",
        ),
        NotMutable => (
            "The target is immutable. Use let mut for a changing value or copy a loop index into a separate variable.",
            "fn main(){let mut n:int=1;n+=1;print(n);}",
            "変更する値には let mut を使ってください。ループ変数は別の変数にコピーできます。",
        ),
        WrongType => (
            "The required type and the supplied type differ. Check nominal names as well as base types. Use base to remove a name when appropriate.",
            "type Count is int;fn main(){let n:int=base(Count(2));}",
            "基本型と名前付き型の両方を確認してください。必要なら base で基本型の値を取り出します。",
        ),
        InvalidOperation => (
            "This operation is not available for these operands. Use values with compatible operations, such as integers for addition.",
            "fn main(){print(1+2);}",
            "演算子が受け取れる型と、値と関数の使い分けを確認してください。",
        ),
        InvalidPolicy => (
            "The boundary policy requires one nonempty closed integer interval. Remove gaps or choose strict checking.",
            "type Hour is int[0..23]=>wrap;fn main(){print(Hour(24));}",
            "空でない連続した整数の閉区間を指定するか、補正規則を外してください。",
        ),
        InvalidEffect => (
            "A validation predicate or helper uses an effect or a dependency whose termination is not established. Use pure terminating operations.",
            "fn main(){let x:int=1;print(x);}",
            "述語とその補助関数から抽選や入出力を除き、検証が終了するようにしてください。",
        ),
        ZeroDivisor => (
            "Division or remainder has a zero divisor. Use a nonzero divisor. A divisor that is zero on only some paths can also fail at runtime.",
            "fn main(){let d:int=?int[0..2];if(d!=0){print(12/d);}}",
            "除算や剰余の計算に入る前に、除数が 0 でないことを確認してください。",
        ),
        InvalidDomain => (
            "The domain cannot support this draw, loop or metadata query. For an integer draw use a finite nonempty population.",
            "fn main(){print(?int[1..6]);}",
            "範囲の上下限と空集合の扱いを確認してください。整数の抽選には有限で空でない集合が必要です。",
        ),
        InvalidOdds => (
            "An exact probability model has a failing or unproved path. Keep every choice finite and every modeled operation valid.",
            "fn main(){print(odds { ?int[1..6] == 1 });}",
            "すべての抽選経路が有限で、演算が失敗しないことを確認してください。",
        ),
        InvalidCorrection => (
            "A boundary action produced a value outside its complete destination domain. Correct the action expression so every applied result is valid.",
            "type Money is int[0..100]{overflow=>value/2;};fn main(){print(Money(150));}",
            "補正後の値が代入先の全制約を満たすように、境界アクションを修正してください。",
        ),
        ConstraintViolation => (
            "The value or all possible candidates violate a constraint. Check the destination constraints and supply an admitted value. If the domain is empty, revise its bounds.",
            "fn main(){let hour:int[0..23]=23;print(hour);}",
            "代入先の範囲や文字列の条件を確認し、許される値がない場合は制約を見直してください。",
        ),
        PredicateError => (
            "A required predicate failed while it was evaluated. Check the underlying operation and supply a value for which it completes.",
            "fn main(){let n:int=1;print(1/n);}",
            "述語の中で失敗した演算を確認し、正常に評価できる値を使ってください。",
        ),
        MissingReturn => (
            "A non-void function can reach its closing brace. Return a value on every reachable path. A void entry may end without returning a value.",
            "fn main(){}",
            "値を返す関数では、末尾に到達するすべての経路に return が必要です。",
        ),
        InvalidOrigin => (
            "Family arithmetic needs a provably equal starting member for both operands. Use base on the operand whose tag should not determine the route.",
            "fn main(){let x:int=1;print(x);}",
            "開始時のメンバーを一意に特定するか、経路に使わない側へ base を適用してください。",
        ),
        MissingEvidence => (
            "The checker cannot prove that every candidate fits. Guard the same value before the write instead of drawing again.",
            "fn main(){let x:int=?int[0..10];if(x<10){let n:int[0..9]=x;print(n);}}",
            "代入する値そのものを条件で絞り込み、確認後に抽選し直さないでください。",
        ),
        UnsupportedCore => (
            "This language feature is outside the implemented subset. Use a supported form, such as a single draw in a finite loop for repeated sampling.",
            "fn main(){for(i in int[1..2]){print(?bool);}}",
            "この版が対応する構文に書き換えてください。未対応という判定だけではプログラムの正否は分かりません。",
        ),
        ResourceLimit => (
            "A compiler work limit stopped checking before a complete verdict. Reduce nesting or the number of alternatives. This is not a rejection of the program by the language.",
            "fn main(){let x:bool=true;print(!x);}",
            "式の入れ子や分岐の候補数を減らしてください。検査は完了していません。",
        ),
        InternalError => (
            "An internal compiler check failed. Try this minimal input and report the failing source with the compiler version. No source edit is known to fix an internal failure.",
            "fn main(){}",
            "最小の入力で再現を試し、コンパイラのバージョンと再現手順を記録してください。",
        ),
    };
    Entry {
        reason,
        example,
        hint,
    }
}

fn lookup(name: &str) -> Option<(&'static str, &'static str)> {
    if let Some(code) = DiagnosticCode::from_name(name) {
        let entry = source(code);
        return Some((entry.reason, entry.example));
    }
    // Driver JSON codes and additional runtime reasons have no source phase.
    Some(match name {
        "UsageError" => (
            "The command line is invalid. Save the example as demo.koi and use kakoi check demo.koi.",
            "fn main(){}",
        ),
        "DriverError" => (
            "A file, toolchain or execution step failed. Check paths and permissions, use kakoi doctor for native builds and inspect any runtime reason in the message.",
            "fn main(){print(1);}",
        ),
        "ChoiceExhausted" => (
            "The test rank stream ended before a draw. Supply one rank per executed draw or unset KAKOI_TEST_RANKS. This example needs one rank, such as 0.",
            "fn main(){print(?bool);}",
        ),
        "InvalidRank" => (
            "An entry in KAKOI_TEST_RANKS is malformed or outside the population. Use unsigned decimal ranks starting at zero. Rank 5 selects 6 here.",
            "fn main(){print(?int[1..6]);}",
        ),
        "RecursionLimit" => (
            "This call would exceed 256 active function frames including main. Check the base case or use a finite loop to reduce call depth.",
            "fn down(n:int)->int{if(n==0){return 0;}return down(n-1);}fn main(){print(down(3));}",
        ),
        "ChoiceUnavailable" => (
            "The random source could not supply bytes. Check the system random device or use kakoi run demo.koi --seed 1 for a reproducible run.",
            "fn main(){print(?bool);}",
        ),
        _ => return None,
    })
}

pub fn run(name: &str) -> Result<u8, (u8, String)> {
    let (reason, example) = lookup(name).ok_or_else(|| {
        (
            2,
            "Unknown diagnostic code. Usage: kakoi explain CODE".into(),
        )
    })?;
    let mut out = io::stdout().lock();
    writeln!(out, "{name}\n{reason}\nExample: {example}")
        .and_then(|_| out.flush())
        .map_err(kakoi_core::output_failure)?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_code_has_a_checked_example_and_hint() {
        for &code in DiagnosticCode::ALL {
            assert_eq!(DiagnosticCode::from_name(code.name()), Some(code));
            let (reason, example) = lookup(code.name()).unwrap();
            assert!(!reason.is_empty() && !source(code).hint.is_empty());
            kakoi_core::validate(example.as_bytes()).unwrap_or_else(|e| panic!("{code:?}: {e:?}"));
        }
    }
}
