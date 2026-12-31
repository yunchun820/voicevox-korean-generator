//! The original two-step Korean phonology rules, with no chat processing.
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    pub kana: String,
    pub has_batchim: bool,
    pub is_hangul: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub kana: String,
    /// Empty for lines passed to the Japanese engine unchanged.
    pub details: Vec<Detail>,
}

// Kana for all 19 initials and 21 vowels, in Unicode Hangul order. Generated
// from the original detailed romkan 0.2.1 conversion with no final consonant.
// This includes the d/t + u and h + w/u substitutions and unconverted filtering.
#[rustfmt::skip]
const KANA: [[&str; 21]; 19] = [
    ["ガ", "ゲ", "ギャ", "エ", "ゴ", "ゲ", "ギョ", "エ", "ゴ", "ワ", "ウェ", "ゴエ", "ギョ", "グ", "ヲ", "ウェ", "ウィ", "ギュ", "グ", "グイ", "ギ"], // ㄱ
    ["ッカ", "ッケ", "ッキャ", "ククエ", "ッコ", "ッケ", "ッキョ", "ククエ", "ッコ", "ククワ", "ククウェ", "ッコエ", "ッキョ", "ック", "ククヲ", "ククウェ", "ククウィ", "ッキュ", "ック", "ックイ", "ッキ"], // ㄲ
    ["ナ", "ネ", "ニャ", "ンエ", "ノ", "ネ", "ニョ", "ンエ", "ノ", "ンワ", "ンウェ", "ノエ", "ニョ", "ヌ", "ンヲ", "ンウェ", "ンウィ", "ニュ", "ヌ", "ヌイ", "ニ"], // ㄴ
    ["ダ", "デ", "ヂャ", "ドエ", "ド", "デ", "ヂョ", "ドエ", "ド", "ドワ", "ドウェ", "ドエ", "ヂョ", "ド", "ドヲ", "ドウェ", "ドウィ", "ヂュ", "ド", "ヅイ", "ヂ"], // ㄷ
    ["ッタ", "ッテ", "ッチャ", "ッチェ", "ット", "ッテ", "ッチョ", "ッチェ", "ット", "トトワ", "トトウェ", "ットエ", "ッチョ", "ッツ", "トトヲ", "トトウェ", "トトウィ", "ッチュ", "ッツ", "ッツイ", "ッティ"], // ㄸ
    ["ラ", "レ", "リャ", "ルエ", "ロ", "レ", "リョ", "ルエ", "ロ", "ルワ", "ルウェ", "ロエ", "リョ", "ル", "ルヲ", "ルウェ", "ルウィ", "リュ", "ル", "ルイ", "リ"], // ㄹ
    ["マ", "メ", "ミャ", "ムエ", "モ", "メ", "ミョ", "ムエ", "モ", "ムワ", "ムウェ", "モエ", "ミョ", "ム", "ムヲ", "ムウェ", "ムウィ", "ミュ", "ム", "ムイ", "ミ"], // ㅁ
    ["バ", "ベ", "ビャ", "エ", "ボ", "ベ", "ビョ", "エ", "ボ", "ワ", "ウェ", "ボエ", "ビョ", "ブ", "ヲ", "ウェ", "ウィ", "ビュ", "ブ", "ブイ", "ビ"], // ㅂ
    ["ッパ", "ッペ", "ッピャ", "ププエ", "ッポ", "ッペ", "ッピョ", "ププエ", "ッポ", "ププワ", "ププウェ", "ッポエ", "ッピョ", "ップ", "ププヲ", "ププウェ", "ププウィ", "ッピュ", "ップ", "ップイ", "ッピ"], // ㅃ
    ["サ", "セ", "シャ", "シェ", "ソ", "セ", "ショ", "シェ", "ソ", "ワ", "ウェ", "ソエ", "ショ", "ス", "ヲ", "ウェ", "ウィ", "シュ", "ス", "スイ", "シ"], // ㅅ
    ["ッサ", "ッセ", "ッシャ", "ッシェ", "ッソ", "ッセ", "ッショ", "ッシェ", "ッソ", "ワ", "ウェ", "ッソエ", "ッショ", "ッス", "ヲ", "ウェ", "ウィ", "ッシュ", "ッス", "ッスイ", "ッシ"], // ㅆ
    ["ア", "エ", "ヤ", "エ", "オ", "エ", "ヨ", "エ", "オ", "ワ", "ウェ", "オエ", "ヨ", "ウ", "ヲ", "ウェ", "ウィ", "ユ", "ウ", "ウイ", "イ"], // ㅇ
    ["ジャ", "ジェ", "ジヤ", "ジエ", "ジョ", "ジェ", "ジヨ", "ジエ", "ジョ", "ジワ", "ジウェ", "ジョエ", "ジヨ", "ジュ", "ジヲ", "ジウェ", "ジウィ", "ジユ", "ジュ", "ジュイ", "ジ"], // ㅈ
    ["ッジャ", "ジジェ", "ジジヤ", "ジジエ", "ッジョ", "ジジェ", "ジジヨ", "ジジエ", "ッジョ", "ジジワ", "ジジウェ", "ッジョエ", "ジジヨ", "ッジュ", "ジジヲ", "ジジウェ", "ジジウィ", "ジジユ", "ッジュ", "ッジュイ", "ッジ"], // ㅉ
    ["チャ", "チェ", "クヒャ", "クフエ", "チョ", "チェ", "クヒョ", "クフエ", "チョ", "クフワ", "クフウェ", "チョエ", "クヒョ", "チュ", "クフヲ", "クフウェ", "クフウィ", "クヒュ", "チュ", "チュイ", "チ"], // ㅊ
    ["カ", "ケ", "キャ", "クエ", "コ", "ケ", "キョ", "クエ", "コ", "クワ", "クウェ", "コエ", "キョ", "ク", "クヲ", "クウェ", "クウィ", "キュ", "ク", "クイ", "キ"], // ㅋ
    ["タ", "テ", "チャ", "チェ", "ト", "テ", "チョ", "チェ", "ト", "トワ", "トウェ", "トエ", "チョ", "ト", "トヲ", "トウェ", "トウィ", "チュ", "ト", "ツイ", "チ"], // ㅌ
    ["パ", "ペ", "ピャ", "プエ", "ポ", "ペ", "ピョ", "プエ", "ポ", "プワ", "プウェ", "ポエ", "ピョ", "プ", "プヲ", "プウェ", "プウィ", "ピュ", "プ", "プイ", "ピ"], // ㅍ
    ["ハ", "ヘ", "ヒャ", "フエ", "ホ", "ヘ", "ヒョ", "フエ", "ホ", "フワ", "フウェ", "ホエ", "ヒョ", "フ", "フヲ", "フウェ", "フウィ", "ヒュ", "フ", "フイ", "ヒ"], // ㅎ
];

// Unicode decimal blocks recognized by the original number converter, including
// Japanese full-width digits. Non-decimal numerals are left untouched.
fn decimal(c: char) -> Option<usize> {
    const ZEROES: &[u32] = &[
        0x30, 0x660, 0x6f0, 0x7c0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6, 0xc66, 0xce6, 0xd66,
        0xde6, 0xe50, 0xed0, 0xf20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946, 0x19d0, 0x1a80, 0x1a90,
        0x1b50, 0x1bb0, 0x1c40, 0x1c50, 0xa620, 0xa8d0, 0xa900, 0xa9d0, 0xa9f0, 0xaa50, 0xabf0,
        0xff10, 0x104a0, 0x10d30, 0x11066, 0x110f0, 0x11136, 0x111d0, 0x112f0, 0x11450, 0x114d0,
        0x11650, 0x116c0, 0x11730, 0x118e0, 0x11950, 0x11c50, 0x11d50, 0x11da0, 0x16a60, 0x16ac0,
        0x16b50, 0x1d7ce, 0x1d7d8, 0x1d7e2, 0x1d7ec, 0x1d7f6, 0x1e140, 0x1e2f0, 0x1e950, 0x1fbf0,
    ];
    if !c.is_numeric() {
        return None;
    }
    let n = c as u32;
    let idx = ZEROES.partition_point(|&zero| zero <= n);
    let digit = n - ZEROES[idx.checked_sub(1)?];
    (digit < 10).then_some(digit as usize)
}

const NUM: [char; 10] = ['영', '일', '이', '삼', '사', '오', '육', '칠', '팔', '구'];

fn read_integer(digits: &[usize], starts_zero: bool) -> String {
    let units = ["", "십", "백", "천"];
    let big = ["", "만", "억", "조", "경"];
    let mut spoken = String::new();
    // A leading zero denotes an identifier. Beyond 경, fall back to separate
    // digits rather than overflowing the table or silently dropping digits.
    if starts_zero || digits.len() > 4 * big.len() {
        for (i, &d) in digits.iter().enumerate() {
            if i > 0 {
                spoken.push(' ');
            }
            spoken.push(NUM[d]);
        }
        return spoken;
    }
    for (i, &d) in digits.iter().enumerate() {
        let place = digits.len() - i - 1;
        if d != 0 {
            if d != 1 || place % 4 == 0 {
                spoken.push(NUM[d]);
            }
            spoken.push_str(units[place % 4]);
        }
        if place % 4 == 0 && digits[i.saturating_sub(3)..=i].iter().any(|&x| x != 0) {
            spoken.push_str(big[place / 4]);
        }
    }
    if spoken.starts_with("일만") {
        spoken.remove(0);
    }
    spoken
}

fn number_to_korean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let Some(digit) = decimal(c) else {
            out.push(c);
            continue;
        };
        let mut digits = vec![digit];
        while let Some(d) = chars.peek().copied().and_then(decimal) {
            digits.push(d);
            chars.next();
        }
        // Only remove correctly grouped thousands separators before a
        // monetary unit. A comma in a list is still a spoken pause.
        if digits.len() <= 3 && digit != 0 && matches!(chars.peek(), Some(',' | '，')) {
            let mut look = chars.clone();
            let mut groups = Vec::new();
            while matches!(look.peek(), Some(',' | '，')) {
                look.next();
                let start = groups.len();
                while let Some(d) = look.peek().copied().and_then(decimal) {
                    groups.push(d);
                    look.next();
                }
                if groups.len() - start != 3 {
                    groups.clear();
                    break;
                }
            }
            if !groups.is_empty()
                && matches!(
                    look.clone().find(|c| !c.is_whitespace()),
                    Some('원' | '만' | '억' | '조' | '천' | '백' | '십')
                )
            {
                digits.extend(groups);
                chars = look;
            }
        }
        out.push_str(&read_integer(&digits, c == '0'));
        if chars.peek() == Some(&'.') && chars.clone().nth(1).and_then(decimal).is_some() {
            chars.next();
            out.push_str(" 점");
            while let Some(d) = chars.peek().copied().and_then(decimal) {
                out.push(' ');
                out.push(NUM[d]);
                chars.next();
            }
        }
    }
    out
}

const INITIALS: [char; 19] = [
    'ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ',
    'ㅌ', 'ㅍ', 'ㅎ',
];
const NONE: char = '\0';
const FINALS: [char; 28] = [
    NONE, 'ㄱ', 'ㄲ', 'ㄳ', 'ㄴ', 'ㄵ', 'ㄶ', 'ㄷ', 'ㄹ', 'ㄺ', 'ㄻ', 'ㄼ', 'ㄽ', 'ㄾ', 'ㄿ', 'ㅀ',
    'ㅁ', 'ㅂ', 'ㅄ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ',
];

#[derive(Clone, Copy)]
enum Unit {
    Hangul {
        onset: char,
        vowel: usize,
        coda: char,
    },
    Other(char),
}

fn split(c: char) -> Unit {
    if !('가'..='힣').contains(&c) {
        return Unit::Other(c);
    }
    let code = c as usize - '가' as usize;
    Unit::Hangul {
        onset: INITIALS[code / 588],
        vowel: (code % 588) / 28,
        coda: FINALS[code % 28],
    }
}

fn aspirate(c: char) -> char {
    match c {
        'ㄱ' => 'ㅋ',
        'ㄷ' => 'ㅌ',
        'ㅂ' => 'ㅍ',
        'ㅈ' => 'ㅊ',
        _ => c,
    }
}

// The first pass handles liaison, nasalization, liquid assimilation and ㅎ.
fn phonology(coda: char, onset: char) -> (char, char) {
    match (coda, onset) {
        ('ㄶ', 'ㅇ') => (NONE, 'ㄴ'),
        ('ㅀ', 'ㅇ') => (NONE, 'ㄹ'),
        (c, 'ㅇ') if c != 'ㅇ' && c != 'ㅎ' && INITIALS.contains(&c) => (NONE, c),
        ('ㄱ' | 'ㄲ' | 'ㅋ' | 'ㄺ' | 'ㄳ', 'ㄴ' | 'ㅁ') => ('ㅇ', onset),
        ('ㄷ' | 'ㅅ' | 'ㅆ' | 'ㅈ' | 'ㅊ' | 'ㅌ' | 'ㅎ', 'ㄴ' | 'ㅁ') => ('ㄴ', onset),
        ('ㅂ' | 'ㅍ' | 'ㄼ' | 'ㄿ' | 'ㅄ', 'ㄴ' | 'ㅁ') => ('ㅁ', onset),
        ('ㄴ', 'ㄹ') | ('ㄹ', 'ㄴ') => ('ㄹ', 'ㄹ'),
        ('ㄱ' | 'ㄷ' | 'ㅂ' | 'ㅈ', 'ㅎ') => (NONE, aspirate(coda)),
        ('ㅎ', 'ㄱ' | 'ㄷ' | 'ㅂ' | 'ㅈ') => (NONE, aspirate(onset)),
        pair => pair,
    }
}

// Remaining compound finals are split in the original kana conversion step.
fn kana_link(coda: char, onset: char) -> (char, char) {
    match (coda, onset) {
        ('ㄶ', 'ㄱ' | 'ㄷ' | 'ㅂ' | 'ㅈ') => ('ㄴ', aspirate(onset)),
        ('ㅀ', 'ㄱ' | 'ㄷ' | 'ㅂ' | 'ㅈ') => ('ㄹ', aspirate(onset)),
        ('ㄳ', 'ㅇ') => ('ㄱ', 'ㅅ'),
        ('ㄵ', 'ㅇ') => ('ㄴ', 'ㅈ'),
        ('ㄺ', 'ㅇ') => ('ㄹ', 'ㄱ'),
        ('ㄻ', 'ㅇ') => ('ㄹ', 'ㅁ'),
        ('ㄼ', 'ㅇ') => ('ㄹ', 'ㅂ'),
        ('ㄽ', 'ㅇ') => ('ㄹ', 'ㅅ'),
        ('ㄾ', 'ㅇ') => ('ㄹ', 'ㅌ'),
        ('ㄿ', 'ㅇ') => ('ㄹ', 'ㅍ'),
        ('ㅄ', 'ㅇ') => ('ㅂ', 'ㅅ'),
        ('ㅇ' | 'ㅎ', 'ㅇ') => (NONE, 'ㅇ'),
        pair => pair,
    }
}

fn link(units: &mut [Unit], rule: fn(char, char) -> (char, char)) {
    for i in 1..units.len() {
        let (before, after) = units.split_at_mut(i);
        if let (Unit::Hangul { coda, .. }, Unit::Hangul { onset, .. }) =
            (&mut before[i - 1], &mut after[0])
        {
            (*coda, *onset) = rule(*coda, *onset);
        }
    }
}

fn other_kana(c: char) -> String {
    // Single-character romkan mappings apply only to mixed Korean lines.
    const LATIN: [char; 26] = [
        'ア', '브', 'ク', 'ド', 'エ', 'フ', '그', 'フ', 'イ', 'ジ', 'ク', 'ル', 'ム', 'ン', 'オ',
        'プ', 'q', 'ル', '스', 'ト', 'ウ', 'v', 'ウ', 'x', '이', '즈',
    ];
    c.to_lowercase()
        .map(|letter| match letter {
            'a'..='z' => LATIN[letter as usize - 'a' as usize],
            'ㅋ' => 'ク',
            'ㅎ' => 'フ',
            '-' => 'ー',
            other => other,
        })
        .collect()
}

// The counter 원 belongs to the preceding number even with standard spacing.
// Keep a separate flag so unrelated words (e.g. 직원, 원래) keep their reading.
fn money_syllables(spoken: &str) -> (Vec<char>, Vec<bool>) {
    let mut syllables: Vec<char> = Vec::new();
    let mut won = Vec::new();
    let mut iter = spoken.chars().peekable();
    while let Some(c) = iter.next() {
        let mut currency = false;
        if c == '원'
            || (matches!(c, '억' | '만' | '조')
                && syllables
                    .last()
                    .is_some_and(|&p| p == '몇' || p.is_whitespace()))
        {
            let mut end = syllables.len();
            while end > 0 && syllables[end - 1].is_whitespace() {
                end -= 1;
            }
            let mut start = end;
            while start > 0
                && (NUM.contains(&syllables[start - 1])
                    || matches!(
                        syllables[start - 1],
                        '십' | '백' | '천' | '만' | '억' | '조' | '경'
                    ))
            {
                start -= 1;
            }
            let prev = syllables[..end].last().copied();
            let prefix = start.checked_sub(1).map(|i| syllables[i]);
            let boundary = !matches!(prefix, Some('가'..='힣'))
                || matches!(prefix, Some('몇' | '멷' | '수' | '약'))
                || end - start >= 2;
            let amount = start < end && boundary;
            // Join a separated large-number unit only after a numeric
            // component. Do not merge adjacent clauses ending in a particle.
            let big = matches!(c, '억' | '만' | '조')
                && (prev == Some('몇')
                    || (amount && matches!(prev, Some('십' | '백' | '천')))
                    || (amount && iter.clone().find(|ch| !ch.is_whitespace()) == Some('원')));
            let counter = c == '원'
                && (amount || prev == Some('몇'))
                && !matches!(
                    iter.peek(),
                    Some(
                        '래' | '칙'
                            | '본'
                            | '고'
                            | '하'
                            | '해'
                            | '장'
                            | '소'
                            | '리'
                            | '서'
                            | '주'
                            | '룸'
                            | '두'
                            | '형'
                    )
                );
            if big || counter {
                syllables.truncate(end);
                won.truncate(end);
                // The final ㅊ in 몇 is neutralized before the independent
                // vowel-initial number 억: 몇억 -> 며덕.
                if prev == Some('몇') && matches!(c, '억' | '원') {
                    syllables[end - 1] = '멷';
                }
                currency = counter;
            }
        }
        syllables.push(c);
        won.push(currency);
    }
    (syllables, won)
}

fn line_details(line: &str) -> Vec<Detail> {
    let spoken = number_to_korean(&line.replace('계', "게"));
    let (syllables, won) = money_syllables(&spoken);
    let mut units: Vec<_> = syllables.iter().copied().map(split).collect();
    link(&mut units, phonology);
    // The special spelling 를 is checked before the compound-final pass.
    let reul: Vec<_> = units
        .iter()
        .map(|u| {
            matches!(
                u,
                Unit::Hangul {
                    onset: 'ㄹ',
                    vowel: 18,
                    coda: 'ㄹ'
                }
            )
        })
        .collect();
    link(&mut units, kana_link);
    let len = units.len();
    units
        .into_iter()
        .enumerate()
        .map(|(i, unit)| match unit {
            Unit::Other(c) => Detail {
                kana: other_kana(c),
                has_batchim: false,
                is_hangul: false,
            },
            Unit::Hangul {
                onset,
                vowel,
                mut coda,
            } => {
                let initial = INITIALS.iter().position(|&c| c == onset).unwrap();
                // The original mapping for both ㄱ+ㅝ and ㅂ+ㅝ is just ヲ:
                // it loses the initial even after liaison (직원 -> 지권).
                let mut kana = if won[i] || (vowel == 14 && matches!(onset, 'ㄱ' | 'ㅂ')) {
                    match onset {
                        'ㄱ' => "グウォ",
                        'ㄴ' => "ヌウォ",
                        'ㅂ' => "ブウォ",
                        'ㄹ' => "ルウォ",
                        'ㅁ' => "ムウォ",
                        'ㄷ' => "ドゥウォ",
                        _ => "ウォ",
                    }
                } else {
                    KANA[initial][vowel]
                }
                .to_owned();
                if syllables[i] == '영' && won.get(i + 1) == Some(&true) {
                    coda = 'ㅇ';
                }
                kana.push_str(match coda {
                    NONE => "",
                    _ if reul[i] => "",
                    'ㄴ' | 'ㄵ' | 'ㄶ' | 'ㅇ' => "ン",
                    'ㄹ' | 'ㄽ' | 'ㄾ' | 'ㅀ' => "ル",
                    'ㄼ' | 'ㄿ' => "プ",
                    'ㄻ' | 'ㅁ' if i + 1 < len => "ン",
                    'ㄻ' | 'ㅁ' => "ム",
                    'ㅎ' => "ト",
                    _ => "ッ",
                });
                Detail {
                    kana,
                    has_batchim: coda != NONE,
                    is_hangul: true,
                }
            }
        })
        .collect()
}

/// Bound each engine request, never the user's input. Convert complete lines
/// first so the split cannot alter liaison or the pronunciation of final ㅁ.
pub fn chunks(text: &str) -> Vec<Part> {
    const TARGET: usize = 120;
    let mut result = Vec::new();
    for line in text.split([
        '\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}',
        '\u{2029}',
    ]) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let korean = line.chars().any(|c| matches!(c, '가'..='힣' | 'ㄱ'..='ㆎ'));
        let units = if korean {
            line_details(line)
        } else {
            line.chars()
                .map(|c| Detail {
                    kana: c.to_string(),
                    has_batchim: false,
                    is_hangul: false,
                })
                .collect()
        };
        let mut start = 0;
        while start < units.len() {
            let mut end = start;
            let mut size = 0;
            let (mut sentence, mut space) = (None, None);
            while end < units.len() {
                let kana = units[end].kana.as_str();
                size += kana.chars().count();
                if size > TARGET && end > start {
                    break;
                }
                end += 1;
                match kana {
                    "." | "?" | "!" | "。" | "？" | "！" | "…" => sentence = Some(end),
                    "," | "、" | "，" => space = Some(end),
                    _ if kana.trim().is_empty() => space = Some(end),
                    _ => {}
                }
            }
            if end < units.len() {
                end = sentence.or(space).unwrap_or(end);
            }
            let slice = &units[start..end];
            let kana: String = slice.iter().map(|d| d.kana.as_str()).collect();
            if !kana.trim().is_empty() {
                result.push(Part {
                    kana,
                    details: if korean { slice.to_vec() } else { Vec::new() },
                });
            }
            start = end;
        }
    }
    result
}

// VOICEVOX reads ヲ as a plain /o/ and グォ as two distinct vowels.
// For 권, 눤 etc. retain the consonant but remove its carrier vowel and
// attach it directly to /wo/. Match the measured mora pair, not a character
// offset: spaces and punctuation are absent from the engine's mora sequence.
fn link_won(phrases: &mut [Value], part: &Part) {
    let mut moras: Vec<_> = phrases
        .iter_mut()
        .filter_map(|p| p.get_mut("moras").and_then(Value::as_array_mut))
        .flatten()
        .collect();
    let mut start = 0;
    for detail in part.details.iter().filter(|d| d.is_hangul) {
        let Some((head, _)) = detail.kana.split_once("ウォ") else {
            continue;
        };
        if head.is_empty() {
            continue;
        }
        let candidates = start..moras.len().saturating_sub(1);
        for i in candidates {
            if moras[i]["text"] != head || !moras[i]["consonant"].is_string() {
                continue;
            }
            if moras[i + 1]["text"] == "ウォ" && moras[i + 1]["consonant"] == "w" {
                if let Some(duration) = moras[i + 1]["consonant_length"].as_f64() {
                    moras[i + 1]["consonant_length"] = duration.min(0.04).into();
                }
                start = i + 2;
            } else if i + 2 < moras.len()
                && moras[i + 1]["text"] == "ウ"
                && moras[i + 2]["text"] == "オ"
            {
                // Before particles Open JTalk can split グウォ into グウ / オ.
                // Keep the same phrase/accent indices, but synthesize /g/+/wo/.
                moras[i + 1]["vowel_length"] = 0.0.into();
                let next = &mut moras[i + 2];
                next["text"] = "ウォ".into();
                next["consonant"] = "w".into();
                next["consonant_length"] = 0.04.into();
                start = i + 3;
            } else {
                continue;
            }
            moras[i]["vowel_length"] = 0.0.into();
            break;
        }
    }
}

/// Match each syllable to the engine's moras before shortening a trailing u/o.
/// A mora can contain two kana (e.g. キャ) and should never be split in half.
pub fn adjust_batchim(query: &mut Value, part: &Part) {
    if part.details.is_empty() {
        return;
    }
    let Some(phrases) = query
        .get_mut("accent_phrases")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    let mut moras = phrases
        .iter_mut()
        .filter_map(|p| p.get_mut("moras").and_then(Value::as_array_mut))
        .flatten();
    for detail in &part.details {
        let target = detail.kana.chars().count();
        let (mut length, mut count) = (0, 0);
        let mut last = None;
        while length < target {
            let Some(mora) = moras.next() else { break };
            let text = mora["text"].as_str().unwrap_or_default();
            if !text.is_empty() {
                length += text.chars().count();
                count += 1;
                last = Some(mora);
            }
        }
        if !detail.has_batchim || count < 2 {
            continue;
        }
        let Some(mora) = last else { continue };
        let text = mora["text"].as_str().unwrap_or_default();
        if text.chars().count() != 1 || matches!(text, "ん" | "ン" | "っ" | "ッ") {
            continue;
        }
        if matches!(mora["vowel"].as_str(), Some("u" | "o")) {
            mora["vowel_length"] = Value::from(0.02);
            if let Some(duration) = mora["consonant_length"].as_f64() {
                mora["consonant_length"] = Value::from(duration * 1.2);
            }
        }
    }
    if part.kana.contains("ウォ") {
        link_won(phrases, part);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(text: &str) -> String {
        chunks(text).into_iter().map(|part| part.kana).collect()
    }

    #[test]
    fn numbers() {
        assert_eq!(
            number_to_korean("0 010 123 10001 3.14 １００"),
            "영 영 일 영 백이십삼 만일 삼 점 일 사 백"
        );
        assert_eq!(read("3.14원"), read("삼 점 일 사원"));
        assert_eq!(number_to_korean(&"1".repeat(21)), vec!["일"; 21].join(" "));
    }

    #[test]
    fn won_uses_the_preceding_number_and_links_following_particles() {
        for (example, expected) in [
            ("수십억원", "スシボグウォン"),
            ("수십억 원", "スシボグウォン"),
            ("수십 억 원", "スシボグウォン"),
            ("수십억 원이", "スシボグウォニ"),
            ("수십억원을", "スシボグウォヌル"),
            ("수백억 원", "スベゴグウォン"),
            ("몇억 원", "ミョドグウォン"),
            ("몇 억원", "ミョドグウォン"),
            ("수십만 원", "スシンマヌウォン"),
            ("수백만원", "スベンマヌウォン"),
            ("천 원", "チョヌウォン"),
            ("백원", "ベグウォン"),
            ("10원", "シブウォン"),
            ("5원", "オウォン"),
            ("0원", "ヨンウォン"),
            ("1,000,000,000원", "シボグウォン"),
            ("１，０００ 원", "チョヌウォン"),
        ] {
            assert_eq!(read(example), expected, "{example}");
        }
        for (a, b) in [
            ("3 억 원", "삼억원"),
            ("10억 3천만 원입니다.", "십억 삼천만원입니다."),
            (
                "대금은 2,500만 원으로 받습니다.",
                "대금은 이천오백만원으로 받습니다.",
            ),
            ("수십억원의 손실", "수십억 원의 손실"),
        ] {
            assert_eq!(chunks(a), chunks(b));
        }
        for ordinary in [
            "하지만 원래",
            "나만 원한다",
            "원칙",
            "기억 원본",
            "선수 명단",
            "이 원주율",
            "원하는 만큼",
            "이것만 원해",
        ] {
            let (chars, markers) = money_syllables(ordinary);
            assert_eq!(chars.into_iter().collect::<String>(), ordinary);
            assert!(!markers.iter().any(|b| *b));
        }
        assert_eq!(number_to_korean("1,20원"), "일,이십원");
        assert_eq!(number_to_korean("1,234명"), "일,이백삼십사명");
        assert_eq!(read("グウォン"), "グウォン");
    }

    #[test]
    fn currency_glide_targets_only_the_matching_mora_pair() {
        let part = &chunks("금액은, 수십억 원입니다.")[0];
        let mut query = json!({"accent_phrases":[
            {"moras":[{"text":"グ","consonant":"g","vowel":"u","vowel_length":0.08},{"text":"オ","vowel":"o","vowel_length":0.13}]},
            {"moras":[{"text":"グ","consonant":"g","vowel":"u","vowel_length":0.1,"consonant_length":0.055},
                      {"text":"ウォ","consonant":"w","consonant_length":0.09,"vowel":"o","vowel_length":0.14}]}
        ]});
        adjust_batchim(&mut query, part);
        let phrases = &query["accent_phrases"];
        assert_eq!(phrases[0]["moras"][0]["vowel_length"], 0.08);
        assert_eq!(phrases[1]["moras"][0]["vowel_length"], 0.);
        assert_eq!(phrases[1]["moras"][0]["consonant_length"], 0.055);
        assert_eq!(phrases[1]["moras"][1]["consonant_length"], 0.04);
        assert_eq!(phrases[1]["moras"][1]["vowel_length"], 0.14);
    }

    #[test]
    fn split_won_across_accent_phrases_keeps_the_w_glide() {
        assert_eq!(read("직원"), read("지권"));
        assert_eq!(read("수십억원"), read("수시버권"));
        let mut query = json!({"accent_phrases":[
            {"accent":1,"moras":[{"text":"グ","consonant":"g","vowel":"u","vowel_length":0.1},
                                 {"text":"ウ","vowel":"u","vowel_length":0.09}]},
            {"accent":2,"moras":[{"text":"オ","vowel":"o","vowel_length":0.14,"pitch":5.7},
                                 {"text":"ニ","consonant":"n","vowel":"i","vowel_length":0.13}]}
        ]});
        adjust_batchim(&mut query, &chunks("수십억 원입니다.")[0]);
        let phrases = &query["accent_phrases"];
        assert_eq!(phrases[0]["moras"][0]["vowel_length"], 0.);
        assert_eq!(phrases[0]["moras"][1]["vowel_length"], 0.);
        assert_eq!(phrases[1]["moras"][0]["consonant"], "w");
        assert_eq!(phrases[1]["moras"][0]["vowel_length"], 0.14);
        assert_eq!(phrases[1]["moras"][0]["pitch"], 5.7);
        assert_eq!(phrases[1]["accent"], 2);
    }

    #[test]
    fn pronunciation() {
        assert_eq!(read("안녕하세요"), "アンニョンハセヨ");
        assert_eq!(read("국물"), "グンムル");
        assert_eq!(read("계"), "ゲ");
        assert_eq!(read("를"), "ル");
        for (spelling, sound) in [
            ("국물", "궁물"),
            ("설날", "설랄"),
            ("신라", "실라"),
            ("옷이", "오시"),
            ("좋다", "조타"),
            ("읽어", "일거"),
        ] {
            assert_eq!(read(spelling), read(sound), "{spelling}");
        }
    }

    #[test]
    fn verbatim_and_mixed_text() {
        assert!(chunks("\r\n  \t").is_empty());
        assert_eq!(read("(가가가가!!!) ㅋㅋㅋ"), "(ガガガガ!!!) ククク");
        assert_eq!(read("가ABC-12"), "ガア브クーシビ");
        let parts = chunks("한글\r\n Hello, WORLD! 42\nこんにちは。");
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[1].kana, "Hello, WORLD! 42");
        assert!(parts[1].details.is_empty());
        assert_eq!(parts[2].kana, "こんにちは。");
    }

    #[test]
    fn long_lines_have_no_truncation() {
        let text = "삼".repeat(2000);
        assert_eq!(read(&text), "サン".repeat(1999) + "サム");
        let parts = chunks(&text);
        assert!(parts.len() > 1);
        for p in parts {
            assert!(p.kana.chars().count() <= 120);
            assert_eq!(
                p.kana,
                p.details
                    .iter()
                    .map(|d| d.kana.as_str())
                    .collect::<String>()
            );
        }
    }

    #[test]
    fn batchim_crosses_phrases_but_skips_special_moras() {
        for name in ["ル", "ン", "ッ", "キャ"] {
            let mut query = json!({"accent_phrases": [
                {"moras": [{"text": "ム", "vowel": "u", "vowel_length": 0.1}]},
                {"moras": [{"text": name, "vowel": "u", "vowel_length": 0.1, "consonant_length": 0.05}]}
            ]});
            adjust_batchim(&mut query, &chunks("물")[0]);
            let phrases = &query["accent_phrases"];
            assert_eq!(phrases[0]["moras"][0]["vowel_length"], 0.1);
            let last = &phrases[1]["moras"][0];
            assert_eq!(last["vowel_length"], if name == "ル" { 0.02 } else { 0.1 });
            assert_eq!(
                last["consonant_length"],
                if name == "ル" { 0.06 } else { 0.05 }
            );
        }
    }
}
