//! Human diagnostics only. JSON always uses the original English records.
use kakoi_core::{Diagnostic, DiagnosticCode, Evidence};
use std::io;

pub fn read_error(error: &io::Error) -> String {
    let reason = match error.kind() {
        io::ErrorKind::NotFound => "ファイルが見つかりません。",
        io::ErrorKind::PermissionDenied => "ファイルの読み取り権限がありません。",
        io::ErrorKind::IsADirectory => {
            "ディレクトリが指定されています。ファイルを指定してください。"
        }
        _ => "ファイルを読み込めません。",
    };
    match error.raw_os_error() {
        Some(n) => format!("{reason}（OS エラー {n}）"),
        None => reason.into(),
    }
}

fn syntax(message: &str) -> String {
    if let Some(key) = message
        .strip_prefix("invalid ")
        .and_then(|m| m.strip_suffix(" constraint value"))
    {
        return format!("制約「{key}」に指定した値の構文が正しくありません。");
    }
    let item = match message {
        "expected type or fn" => "type または fn",
        "expected identifier" => "識別子",
        "expected integer" => "整数",
        "expected min, max or size" => "min、max、size のいずれか",
        "expected a boundary policy" => "境界での補正規則",
        "expected underflow or overflow" => "underflow または overflow",
        "expected a lifetime attribute" => "有効期間の属性",
        "expected an adjacent duration unit" => "数値の直後に時間の単位",
        "expected a constraint name or a constant" => "制約名または定数",
        "expected '..' after a fraction" => "分数の後に '..'",
        "expected a number" => "数値",
        "expected a constant" => "定数",
        "comparisons cannot be chained" => return "比較演算子は連続して書けません。".into(),
        m if m.starts_with("expected '") => &m["expected ".len()..],
        _ => return "この位置の構文が正しくありません。".into(),
    };
    format!("{item} が必要です。")
}

fn actual(value: &str) -> String {
    match value
        .strip_prefix("a string of ")
        .and_then(|s| s.strip_suffix(" UTF-8 bytes"))
    {
        Some(n) => format!("UTF-8 で {n} バイトの文字列"),
        None => value.into(),
    }
}

// Identical wording for the primary error and subsequent loop positions.
// Never split rendered English messages: literals can contain any delimiter.
fn evidence(code: DiagnosticCode, ev: &Evidence) -> String {
    let dest = &ev.destination;
    let expected = ev.expected.as_str();
    let got = actual(&ev.actual);
    if code == DiagnosticCode::WrongType {
        return format!("「{dest}」には {expected} 型が必要ですが、実際の型は {got} です。");
    }
    if let Some(ty) = expected
        .strip_suffix(" (empty domain)")
        .or_else(|| expected.strip_suffix("[empty]"))
    {
        return format!(
            "「{dest}」の型 {ty} が許す値の集合は空集合です。検査した候補は {got} です。"
        );
    }
    // Only inspect the outer constraint. A quoted prefix or suffix can
    // contain a complete integer set description.
    let constraint = expected.split_once('[');
    // Flow evidence for a character can name just the destination type.
    let condition = if ev.actual.starts_with('\'') && constraint.is_none() {
        format!("文字の制約（型 {expected}）")
    } else if let Some((ty, excluded)) = constraint
        .and_then(|(ty, rule)| Some((ty, rule.strip_prefix("all except ")?.strip_suffix(']')?)))
    {
        format!("制約 {ty}（{excluded} を除くすべての整数）")
    } else {
        format!("制約 {expected}")
    };
    let observation = match constraint {
        Some((_, rule)) if rule.starts_with("len: ") => "検査した文字列の Unicode スカラー値の数",
        Some((_, rule)) if rule.starts_with("bytes: ") => "検査した文字列の UTF-8 バイト数",
        _ => "検査した候補",
    };
    if code == DiagnosticCode::MissingEvidence {
        format!(
            "「{dest}」のすべての候補が{condition} を満たすと証明できません。{observation}は {got} です。"
        )
    } else {
        format!("「{dest}」の{condition} を満たしません。{observation}は {got} です。")
    }
}

pub fn cause(d: &Diagnostic, code: DiagnosticCode, input: &[u8]) -> String {
    use DiagnosticCode::*;
    if let Some(ev) = &d.evidence {
        return evidence(code, ev);
    }
    let message = d.message.as_str();
    let name = || String::from_utf8_lossy(&input[d.span.0..d.span.1]);
    match code {
        InvalidEncoding => "正しい UTF-8 ではないバイト列があります。",
        InvalidToken => match message {
            "unterminated comment" => "コメントが閉じられていません。",
            "malformed quoted literal or escape" => {
                "リテラルまたはエスケープ表記が正しくありません。"
            }
            "unterminated pattern" => "パターンが閉じられていません。",
            "malformed pattern" => "パターンの書式が正しくありません。",
            _ => "この文字はここでは使えません。",
        },
        SyntaxError => return syntax(message),
        MissingType => "束縛には宣言する型が必要です。",
        ObsoleteSyntax => "var は廃止されました。変更可能な束縛には let mut を使ってください。",
        UnsupportedExtension => return format!("「{}」に必要な拡張機能が無効です。", name()),
        DuplicateBinding if message == "cannot declare 'print'" => {
            "組み込みの print は宣言し直せません。"
        }
        DuplicateBinding => return format!("「{}」はすでに宣言されています。", name()),
        InvalidEntry => match message {
            "missing fn main()" => "実行開始点の fn main() がありません。",
            "main must be a function" => "main は関数として定義する必要があります。",
            _ => "main 関数の引数または戻り値の型が正しくありません。",
        },
        UnknownType => return format!("型「{}」が見つかりません。", name()),
        UnknownName if message.starts_with("unknown callee") => {
            return format!("呼び出し先「{}」が見つかりません。", name());
        }
        UnknownName => return format!("値「{}」が見つかりません。", name()),
        DependencyCycle => {
            return format!(
                "型の依存関係が循環しています（{}）。",
                message
                    .strip_prefix("type cycle involving ")
                    .unwrap_or(&name())
            );
        }
        InvalidDeclaration => match message {
            "void is not a value type" => "void は値の型として使えません。",
            "duplicate condition name" => "同じ条件名が複数回指定されています。",
            "lengths require nonnegative integer constants" => {
                "長さには 0 以上の整数定数が必要です。"
            }
            "alternatives must match the base type" => "選択肢の型と基本型が一致しません。",
            m if m.starts_with("step requires") => {
                "step には下端を含む整数範囲と正の刻み幅が必要です。"
            }
            _ => "この型には指定された制約を適用できません。",
        },
        MissingReturn => "値を返さずに関数の末尾に到達する経路があります。",
        InvalidOrigin => "family の演算で開始時のメンバーを一意に特定できません。",
        InvalidOperation if message.starts_with("void function ") => {
            return format!("関数「{}」は値を返しません。", name());
        }
        WrongArity => {
            let expected = match message.split_whitespace().nth(2).unwrap_or("?") {
                "one" => "1",
                count => count,
            };
            return format!(
                "「{}」の引数は {} 個必要です。指定された引数の数は {} です。",
                name(),
                expected,
                message.split_whitespace().last().unwrap_or("?")
            );
        }
        NotMutable => return format!("「{}」は変更できません。", name()),
        WrongType => match message {
            "void function cannot return a value" => "void 関数では値を返せません。",
            "non-void function must return a value" => "戻り値が必要です。",
            "if condition must be Boolean" => "if の条件には真偽値が必要です。",
            "incompatible set operands" => "集合演算の左右の型が一致しません。",
            "membership requires compatible base types" => {
                "所属判定の値と集合の基本型が一致しません。"
            }
            "logical operands have incompatible nominal types" => {
                "論理演算の左右で名前付き型が異なります。"
            }
            m if m.starts_with("incompatible names ") => {
                if let Some((a, b)) = m["incompatible names ".len()..].split_once(" and ") {
                    return format!("名前付き型 {a} と {b} は一致しません。");
                }
                "名前付き型が一致しません。"
            }
            _ => "要求された型と値の型が一致しません。",
        },
        InvalidOperation if message == "logical operands must be Boolean" => {
            "論理演算の引数には真偽値が必要です。"
        }
        InvalidOperation if message.ends_with("is not a value") => {
            return format!("「{}」は値として使えません。", name());
        }
        InvalidOperation if message.ends_with("is not callable") => {
            return format!("「{}」は呼び出せません。", name());
        }
        InvalidOperation if message.starts_with("'print'") => {
            "print の呼び出し結果は値として使えません。"
        }
        InvalidOperation => {
            // Debug names such as Int can also be user-defined type names.
            // The checker reports the operands' base types for this operation.
            if let Some(types) = message
                .strip_prefix("cannot apply ")
                .and_then(|m| m.split_once(" to ["))
                .and_then(|(_, types)| types.strip_suffix(']'))
            {
                let types = types.to_ascii_lowercase().replace(", ", " と ");
                return format!("基本型 {types} には演算子「{}」を適用できません。", name());
            }
            return format!("この型には演算子「{}」を適用できません。", name());
        }
        InvalidPolicy => return format!("「{}」には空でない整数の閉区間が一つ必要です。", name()),
        InvalidEffect => {
            "述語または補助関数に許可されない操作か、終了を証明できない依存関係があります。"
        }
        ZeroDivisor => "除算または剰余の除数が 0 です。",
        InvalidDomain => match message {
            "a draw requires a finite nonempty integer domain" => {
                "整数の抽選には有限で空でない集合が必要です。"
            }
            "the unrestricted string domain is infinite" => "制約のない文字列の集合は無限です。",
            "iteration requires a finite integer domain" => "反復には有限の整数集合が必要です。",
            _ => {
                let domain = message.split_whitespace().next().unwrap_or("この集合");
                return format!("「{domain}」では「{}」を取得できません。", name());
            }
        },
        InvalidCorrection => "補正後の値が代入先の制約を満たしません。",
        ConstraintViolation => "値が指定された制約を満たしません。",
        PredicateError => "必要な述語の評価中にエラーが発生しました。",
        MissingEvidence => "すべての候補が制約を満たすと証明できません。",
        UnsupportedCore => {
            let feature = match message.strip_suffix(" is outside the supported compiler subset") {
                Some("counted draw") => "回数を指定する抽選",
                Some("user-defined function") => "ユーザー定義関数",
                Some("non-integer iteration") => "整数以外の集合の反復",
                Some("non-integer or non-Boolean draw") => "整数と真偽値以外の抽選",
                Some("extended range") => "拡張範囲",
                Some("predicate") => "述語",
                Some("non-integer set operation") => "整数以外の集合演算",
                Some("non-integer metadata") => "整数以外の型のメタデータ",
                Some("directional policy") => "方向別の補正規則",
                Some("boundary policy") => "この補正規則",
                Some("aggregate literal") => "複合リテラル",
                Some("selector") => "要素の選択",
                Some("function call") => "この関数呼び出し",
                Some("other scalar alternatives") => "この型の選択肢",
                Some("type metadata") => "この型のメタデータ",
                Some("membership") => "この所属判定",
                Some("draw") => "この抽選",
                Some(feature) => feature,
                None => "この構文",
            };
            return format!("「{feature}」はこのコンパイラでは未対応です。");
        }
        ResourceLimit => match message {
            "integer computation exceeded 1048576 magnitude bits" => {
                "整数の絶対値が 1048576 ビットを超えました。"
            }
            "integer analysis exceeded 67108864 cumulative bits" => {
                "整数解析の累積値が 67108864 ビットを超えました。"
            }
            "flow analysis exceeded 1048576 work units" => {
                "フロー解析の処理量が上限の 1048576 を超えました。"
            }
            "loop analysis exceeded 65536 explicit ranks" => {
                "ループの解析回数が 65536 を超えました。"
            }
            "flow join exceeded 4096 distinct alternatives" => {
                "合流時の候補数が 4096 を超えました。"
            }
            "Boolean evaluation exceeded 4096 alternatives" => {
                "真偽値の評価で候補数が 4096 を超えました。"
            }
            "short-circuit evaluation exceeded 4096 alternatives" => {
                "短絡評価で候補数が 4096 を超えました。"
            }
            _ => "コンパイラの処理量が上限を超えました。",
        },
        InternalError => "コンパイラ内部の検証に失敗しました。",
        InvalidOdds => "確率モデルに失敗または証明できない経路があります。",
    }
    .into()
}

pub fn note(d: &Diagnostic, code: DiagnosticCode, index: usize) -> String {
    let (ranks, detail) = d.related_details(index);
    let position = if ranks.is_empty() {
        String::new()
    } else {
        format!("ループの位置（0 始まり）{ranks:?}")
    };
    if let Some(ev) = detail {
        let separator = if ranks.is_empty() { "" } else { "、" };
        return format!("{position}{separator}{}", evidence(code, ev));
    }
    if !ranks.is_empty() {
        return position;
    }
    match d.related[index].message.as_str() {
        "first declaration" => "最初の宣言",
        "first binding" => "最初の束縛",
        "immutable binding" => "変更できない束縛の宣言",
        "cycle member" => "循環に含まれる型",
        "validation dependency" => "述語の検証に必要な依存先",
        "cycle closes here" => "ここで依存関係が循環します",
        "prohibited effect" => "ここに許可されない操作があります",
        "predicate returned false" => "この述語が偽になりました",
        message if message.starts_with("predicate operation failed:") => {
            "述語内の演算に失敗しました"
        }
        _ => "同じ位置で別の違反が発生しました。",
    }
    .into()
}
