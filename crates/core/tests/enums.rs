use kakoi_core::{check, check_all};

fn run(source: &str) -> Vec<u8> {
    let program = check(source.as_bytes()).unwrap_or_else(|errors| panic!("{source}: {errors:?}"));
    let mut output = Vec::new();
    program.interpret(&mut output).unwrap();
    output
}

#[test]
fn simple_enum_values_metadata_membership_and_function_returns_execute() {
    let source = "type Coin=enum {Heads,Tails};type Alias=Coin;
        fn identity(value:Coin)->Coin{return value;}
        type Box=struct {coin:Coin;};
        fn main(){let coin:Coin=identity(Coin.Heads);let box:Box={coin:coin};
            print(coin,coin==Coin.Heads,coin in Alias,Alias::size,box.coin);}";
    assert_eq!(run(source), b"Heads true true 2 Heads\n");
}

#[test]
fn duplicate_and_unknown_enum_variants_are_rejected() {
    let duplicate = "type Coin=enum {Heads,Heads};fn main(){}";
    let errors = check_all(duplicate.as_bytes()).unwrap_err();
    assert!(errors.iter().any(|error| error.code == "DuplicateBinding"));

    let unknown = "type Coin=enum {Heads,Tails};fn main(){print(Coin.Unknown);}";
    let errors = check_all(unknown.as_bytes()).unwrap_err();
    assert!(errors.iter().any(|error| error.code == "UnknownName"));
}

#[test]
fn unsupported_enum_metadata_has_stable_diagnostics_in_main_and_functions() {
    let sources = [
        "type Coin=enum {Heads,Tails};fn main(){print(Coin::min);}",
        "type Coin=enum {Heads,Tails};fn inspect(){print(Coin::min);}fn main(){}",
    ];
    let diagnostics = sources.map(|source| {
        let errors = check_all(source.as_bytes()).unwrap_err();
        let error = errors
            .iter()
            .find(|error| error.message.contains("enum 'Coin' has no min metadata"))
            .unwrap();
        (error.code, error.message.as_str())
    });
    assert_eq!(diagnostics[0], diagnostics[1]);
    assert_eq!(
        diagnostics[0],
        ("InvalidDomain", "enum 'Coin' has no min metadata")
    );
    assert_eq!(diagnostics[0], ("InvalidDomain", "enum 'Coin' has no min metadata"));
}
