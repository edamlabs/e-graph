use crate::facts::Count;

#[test]
fn a_count_reads_back_from_its_word() {
    let counts = [Count::Estimate, Count::O200k];
    assert_eq!(counts.map(|count| count.word().parse::<Count>()), counts.map(Ok));
    assert!("cl100k".parse::<Count>().is_err_and(|e| e.contains("estimate, o200k")));
}
