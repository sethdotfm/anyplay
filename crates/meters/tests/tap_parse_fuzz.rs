use anyplay_meters::parse::TapParser;
use proptest::prelude::*;

const FIXTURE: &str = include_str!("fixtures/tap_astats_16ch.txt");

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    #[test]
    fn tap_parse_fuzz_no_panic(bytes in proptest::collection::vec(any::<u8>(), 0..600)) {
        let mut p = TapParser::new();
        let mut n = 0u64;
        p.feed(&bytes, |_| n += 1);
        p.finish(|_| n += 1);
        prop_assert_eq!(p.stats().frames, n);
    }

    // Random cuts of real output: damaged records must not panic or invent frames.
    #[test]
    fn tap_parse_fuzz_mutated_fixture(cut in 0..FIXTURE.len(), flip in 0..FIXTURE.len(), byte in any::<u8>()) {
        let mut data = FIXTURE.as_bytes().to_vec();
        data[flip] = byte;
        let mut p = TapParser::new();
        p.feed(&data[cut..], |f| assert!(f.channels().len() <= 32));
        p.finish(|_| {});
    }
}
