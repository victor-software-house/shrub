use super::*;

#[tokio::test]
async fn completes_a_single_candidate() {
    let shell = shell_completing("alpha beta").await;
    let (outcome, _) = read(&mut reader(), &shell, b"cmd be\t\r").await;
    assert_eq!(outcome, input("cmd beta \n"));
}

#[tokio::test]
async fn extends_ambiguous_words_then_lists_candidates() {
    let shell = shell_completing("alpha1 alpha2 beta").await;

    let (outcome, drawn) = read(&mut reader(), &shell, b"cmd a\t\r").await;
    assert_eq!(outcome, input("cmd alpha\n"));
    assert_eq!(drawn.matches('\x07').count(), 0, "{drawn:?}");

    // With nothing to extend, the first Tab rings the bell and a second
    // lists the candidates, below the line, which is then drawn
    // again.
    let (outcome, drawn) = read(&mut reader(), &shell, b"cmd alpha\t\t\r").await;
    assert_eq!(outcome, input("cmd alpha\n"));
    assert_eq!(drawn.matches('\x07').count(), 1, "{drawn:?}");
    assert_eq!(
        shown(&drawn).0,
        ["$ cmd alpha", "alpha1  alpha2", "$ cmd alpha"]
    );

    // Only a second Tab in a row lists them.
    let (_, drawn) = read(&mut reader(), &shell, b"cmd alpha\tx\x7f\t\r").await;
    assert_eq!(shown(&drawn).0, ["$ cmd alpha"], "{drawn:?}");
}

#[tokio::test]
async fn lists_ambiguous_candidates_straight_away_in_basic_mode() {
    let shell = shell_completing("alpha1 alpha2 beta").await;
    let (outcome, drawn) = read(&mut basic_reader(), &shell, b"cmd a\t\r").await;
    assert_eq!(outcome, input("cmd a\n"));
    assert_eq!(
        drawn,
        indoc! {"
            $ cmd a
            alpha1
            alpha2
            $ cmd a
        "}
    );
}

#[tokio::test]
async fn rings_the_bell_when_nothing_completes() {
    let shell = shell_completing("alpha").await;

    let (outcome, drawn) = read(&mut reader(), &shell, b"cmd z\t\r").await;
    assert_eq!(outcome, input("cmd z\n"));
    assert_eq!(drawn.matches('\x07').count(), 1, "{drawn:?}");

    let (_, drawn) = read(&mut basic_reader(), &shell, b"cmd z\t\r").await;
    assert_eq!(drawn.matches('\x07').count(), 0, "{drawn:?}");
}

#[tokio::test]
async fn completes_multibyte_words() {
    let shell = shell_completing("été étage 日本語").await;
    let read_keys = async |keys: &str| read(&mut reader(), &shell, keys).await.0;

    // Candidates share `ét`, so Tab extends the word that far.
    assert_eq!(read_keys("cmd é\t\r").await, input("cmd ét\n"));
    assert_eq!(read_keys("cmd éta\t\r").await, input("cmd étage \n"));
    assert_eq!(read_keys("cmd 日\t\r").await, input("cmd 日本語 \n"));
}
