use natural::phonetics::soundex;
use once_cell::sync::Lazy;
use regex::Regex;
use strsim::levenshtein;

/// Builds an n-gram string by cleaning and concatenating words
///
/// Strips punctuation from each word, lowercases, and joins without spaces.
/// This allows matching "Charge B" against "ChargeBee".
fn build_ngram(words: &[&str]) -> String {
    words
        .iter()
        .map(|w| build_match_key(w))
        .collect::<Vec<_>>()
        .concat()
}

fn build_match_key(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

struct CustomWordMatchKey {
    word_index: usize,
    key: String,
}

fn build_custom_word_match_keys(word: &str, word_index: usize) -> Vec<CustomWordMatchKey> {
    let primary_key = build_match_key(word);
    let mut keys = Vec::with_capacity(2);

    // The fallback matcher is intentionally limited to ASCII terms. Its
    // whitespace tokenization and Soundex scoring are not suitable for CJK
    // scripts. Unicode custom words remain available to models that accept
    // them as native decode prompts; they are simply skipped by this fallback.
    if is_supported_fuzzy_key(&primary_key) {
        keys.push(CustomWordMatchKey {
            word_index,
            key: primary_key.clone(),
        });
    }

    if word.contains('&') {
        let expanded_key = build_match_key(&word.replace('&', " and "));
        if is_supported_fuzzy_key(&expanded_key) && expanded_key != primary_key {
            keys.push(CustomWordMatchKey {
                word_index,
                key: expanded_key,
            });
        }
    }

    keys
}

fn is_supported_fuzzy_key(key: &str) -> bool {
    !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric())
}

fn supports_soundex(key: &str) -> bool {
    !key.is_empty() && key.chars().all(|c| c.is_ascii_alphabetic())
}

/// Kölner Phonetik, the German counterpart of Soundex. Unlike Soundex it
/// codes the first letter too, so "Colvoran" and "Kalvoran" sound alike (both
/// 45376). Takes lower-case ASCII letters; anything else is skipped.
fn koelner(key: &str) -> String {
    let letters: Vec<char> = key.chars().filter(|c| c.is_ascii_lowercase()).collect();
    let mut digits = String::new();
    for (i, &c) in letters.iter().enumerate() {
        let prev = if i > 0 { letters[i - 1] } else { ' ' };
        let next = letters.get(i + 1).copied().unwrap_or(' ');
        let code = match c {
            'a' | 'e' | 'i' | 'j' | 'o' | 'u' | 'y' => "0",
            'h' => "",
            'b' => "1",
            'p' => {
                if next == 'h' {
                    "3"
                } else {
                    "1"
                }
            }
            'd' | 't' => {
                if "csz".contains(next) {
                    "8"
                } else {
                    "2"
                }
            }
            'f' | 'v' | 'w' => "3",
            'g' | 'k' | 'q' => "4",
            'c' if i == 0 => {
                if "ahkloqrux".contains(next) {
                    "4"
                } else {
                    "8"
                }
            }
            'c' => {
                if "sz".contains(prev) || !"ahkoqux".contains(next) {
                    "8"
                } else {
                    "4"
                }
            }
            'x' => {
                if "ckq".contains(prev) {
                    "8"
                } else {
                    "48"
                }
            }
            'l' => "5",
            'm' | 'n' => "6",
            'r' => "7",
            's' | 'z' => "8",
            _ => "",
        };
        digits.push_str(code);
    }
    let mut out = String::new();
    for d in digits.chars() {
        if !out.ends_with(d) {
            out.push(d);
        }
    }
    let mut chars = out.chars();
    match chars.next() {
        Some(first) => std::iter::once(first)
            .chain(chars.filter(|&d| d != '0'))
            .collect(),
        None => out,
    }
}

/// How much shorter or longer a heard word may be than the vocabulary word
/// that replaces it (the research's guard, 1 Dec 2026).
const MIN_LENGTH_RATIO: f64 = 0.65;
const MAX_LENGTH_RATIO: f64 = 1.5;

/// What the swap by sound and spelling asks of the user's dictionaries
/// (German and English, `crates/sokki-typos/data`).
pub trait Dictionary {
    /// Every spelling the dictionaries have for `word`, in any case. Empty
    /// means it isn't a word they know.
    fn spellings(&self, word: &str) -> Vec<String>;
}

fn is_known(dictionary: &dyn Dictionary, word: &str) -> bool {
    let key = build_match_key(word);
    !key.is_empty() && !dictionary.spellings(&key).is_empty()
}

/// A word the dictionaries spell in lower case: an ordinary word, not a name
/// ("performance", but not "Paris").
fn is_ordinary(dictionary: &dyn Dictionary, word: &str) -> bool {
    dictionary
        .spellings(word)
        .iter()
        .any(|s| s.chars().next().is_some_and(char::is_lowercase))
}

/// Endings that turn a dictionary word into another form of it
/// (Lehrer -> Lehrerin, Transkript -> Transkripts).
const INFLECTIONS: [&str; 10] = ["s", "es", "n", "en", "e", "er", "in", "innen", "t", "et"];

/// Whether a vocabulary entry may replace other words by sound and spelling:
/// only names and terms do. An ordinary or inflected word as a target
/// overwrites the words it sounds like: on 50 real meetings such entries
/// caused most of 595 wrong swaps (1 Dec 2026,
/// docs/research/vocabulary-auto-fix-2026-12.md).
///
/// Not a target: an entry all in lower case ("uploads", "gepusht"), one
/// whose words are all ordinary dictionary words ("Performance Marketing"),
/// and an unknown entry that is a known word plus an ending ("Lehrerin").
fn is_swap_target(dictionary: &dyn Dictionary, entry: &str) -> bool {
    if !entry.chars().any(char::is_uppercase) {
        return false;
    }
    let parts: Vec<&str> = entry
        .split(|c: char| c.is_whitespace() || c == '-')
        .filter(|p| !p.is_empty())
        .collect();
    if !parts.is_empty() && parts.iter().all(|p| is_ordinary(dictionary, p)) {
        return false;
    }
    if parts.len() == 1 && dictionary.spellings(entry).is_empty() {
        let lower = entry.to_lowercase();
        let inflected = INFLECTIONS.iter().any(|ending| {
            lower.strip_suffix(ending).is_some_and(|stem| {
                stem.chars().count() >= 4 && !dictionary.spellings(stem).is_empty()
            })
        });
        if inflected {
            return false;
        }
    }
    true
}

/// Finds the best matching custom word for a candidate string
///
/// Uses Levenshtein distance and Soundex phonetic matching to find
/// the best match above the given threshold.
///
/// # Arguments
/// * `candidate` - The cleaned/lowercased candidate string to match
/// * `single_word` - Whether the candidate is one heard word (not an n-gram)
/// * `custom_words` - Original custom words (for returning the replacement)
/// * `custom_word_match_keys` - Normalized custom-word keys for comparison
/// * `threshold` - Maximum similarity score to accept
///
/// # Returns
/// The best matching custom word and its score, if any match was found
fn find_best_match<'a>(
    candidate: &str,
    single_word: bool,
    custom_words: &'a [String],
    custom_word_match_keys: &[CustomWordMatchKey],
    threshold: f64,
) -> Option<(&'a String, f64)> {
    if !is_supported_fuzzy_key(candidate) || candidate.chars().count() > 50 {
        return None;
    }

    let mut best_match: Option<&String> = None;
    let mut best_score = f64::MAX;

    for custom_word_key in custom_word_match_keys {
        // Skip if lengths are too different (optimization + prevents over-matching)
        // Use percentage-based check: max 25% length difference (prevents n-grams from
        // matching significantly shorter custom words, e.g., "openaigpt" vs "openai")
        let candidate_len = candidate.chars().count();
        let custom_word_len = custom_word_key.key.chars().count();
        let len_diff = candidate_len.abs_diff(custom_word_len) as f64;
        let max_len = candidate_len.max(custom_word_len) as f64;
        let max_allowed_diff = (max_len * 0.25).max(2.0); // At least 2 chars difference allowed
        if len_diff > max_allowed_diff {
            continue;
        }
        // Nor much shorter or longer than the word it would become: a short
        // word isn't a long name, a compound isn't a name it starts with.
        let ratio = candidate_len as f64 / custom_word_len.max(1) as f64;
        if !(MIN_LENGTH_RATIO..=MAX_LENGTH_RATIO).contains(&ratio) {
            continue;
        }

        // Calculate Levenshtein distance (normalized by length)
        let levenshtein_dist = levenshtein(candidate, &custom_word_key.key);
        let levenshtein_score = if max_len > 0.0 {
            levenshtein_dist as f64 / max_len
        } else {
            1.0
        };

        // Soundex is an English/ASCII phonetic algorithm. Numeric terms can
        // still use edit distance, but must not receive a phonetic boost.
        let both_letters = supports_soundex(candidate) && supports_soundex(&custom_word_key.key);
        let phonetic_match = both_letters
            && (soundex(candidate, &custom_word_key.key)
                // Soundex keeps the first letter as it is, so K/C, S/Z and
                // the like never match. One heard word may also match by
                // Kölner Phonetik: on 50 real meetings that fixed 3 more
                // misheard forms of a name (16 places), while across several
                // words it only added wrong swaps (1 Dec 2026).
                || (single_word && {
                    let code = koelner(&custom_word_key.key);
                    code.chars().count() >= 3 && koelner(candidate) == code
                }));

        // Combine scores: favor phonetic matches, but also consider string similarity
        let combined_score = if phonetic_match {
            levenshtein_score * 0.3 // Give significant boost to phonetic matches
        } else {
            levenshtein_score
        };

        // Accept if the score is good enough (configurable threshold)
        if combined_score < threshold && combined_score < best_score {
            best_match = Some(&custom_words[custom_word_key.word_index]);
            best_score = combined_score;
        }
    }

    best_match.map(|m| (m, best_score))
}

/// Applies custom word corrections to transcribed text using fuzzy matching
///
/// This function corrects words in the input text by finding the best matches
/// from a list of custom words using a combination of:
/// - Levenshtein distance for string similarity
/// - Soundex phonetic matching for pronunciation similarity
/// - N-gram matching for multi-word speech artifacts (e.g., "Charge B" -> "ChargeBee")
///
/// # Arguments
/// * `text` - The input text to correct
/// * `custom_words` - List of custom words to match against
/// * `threshold` - Maximum similarity score to accept (0.0 = exact match, 1.0 = any match)
/// * `dictionary` - The German and English word lists: a heard word they know
///   is never replaced, and an ordinary word is never a replacement
///
/// # Returns
/// The corrected text with custom words applied
pub fn apply_custom_words(
    text: &str,
    custom_words: &[String],
    threshold: f64,
    dictionary: &dyn Dictionary,
) -> String {
    let custom_words: Vec<String> = custom_words
        .iter()
        .filter(|w| is_swap_target(dictionary, w))
        .cloned()
        .collect();
    let custom_words = custom_words.as_slice();
    if custom_words.is_empty() {
        return text.to_string();
    }

    // Pre-compute normalized comparison keys to avoid repeated allocations.
    let custom_word_match_keys: Vec<CustomWordMatchKey> = custom_words
        .iter()
        .enumerate()
        .flat_map(|(index, word)| build_custom_word_match_keys(word, index))
        .collect();

    let words: Vec<&str> = text.split_whitespace().collect();
    let mut result = Vec::new();
    let mut i = 0;

    while i < words.len() {
        let mut best_match: Option<(usize, &String, f64)> = None;

        // Consider n-grams up to three words and choose the closest match. A
        // longest-first match can consume a following ordinary word when both
        // candidates happen to share a Soundex code (for example,
        // "Charge B, che" matching "ChargeBee").
        for n in (1..=3).rev() {
            if i + n > words.len() {
                continue;
            }

            let ngram_words = &words[i..i + n];
            // Do not consume across a punctuation boundary. In
            // "Charge B, che", the comma closes the candidate at "B,".
            if ngram_words[..n.saturating_sub(1)]
                .iter()
                .any(|word| !extract_punctuation(word).1.is_empty())
            {
                continue;
            }
            let ngram = build_ngram(ngram_words);

            if let Some((replacement, score)) = find_best_match(
                &ngram,
                n == 1,
                custom_words,
                &custom_word_match_keys,
                threshold,
            ) {
                // A correct word must not swallow its neighbour: "to
                // Kubernetes" holds "Kubernetes" already, so it stays two
                // words (measured 2026-11-24, scratch replay of TTS dictations).
                let key = build_match_key(replacement);
                if n > 1
                    && (build_ngram(&ngram_words[1..]) == key
                        || build_ngram(&ngram_words[..n - 1]) == key)
                {
                    continue;
                }
                // A real word stays: "Kolibri" is not a misheard "Kolibrix".
                // Only its spelling may change ("claude code" -> "Claude
                // Code"), or a name of several words whose other words are
                // right ("Cloud Code" -> "Claude Code").
                if ngram != key
                    && ngram_words.iter().all(|w| is_known(dictionary, w))
                    && !keeps_a_word(ngram_words, replacement)
                {
                    continue;
                }
                let is_better = best_match
                    .as_ref()
                    .is_none_or(|(_, _, best_score)| score < *best_score);
                if is_better {
                    best_match = Some((n, replacement, score));
                }
            }
        }

        if let Some((n, replacement, _)) = best_match {
            let ngram_words = &words[i..i + n];
            // Extract punctuation from first and last words of the n-gram.
            let (prefix, _) = extract_punctuation(ngram_words[0]);
            let (_, suffix) = extract_punctuation(ngram_words[n - 1]);

            // Preserve case from first word.
            let corrected = preserve_case_pattern(ngram_words[0], replacement);

            result.push(format!("{}{}{}", prefix, corrected, suffix));
            i += n;
        } else {
            result.push(words[i].to_string());
            i += 1;
        }
    }

    result.join(" ")
}

/// Whether `words` stand for the name `replacement` word by word: at least
/// one of them already right, the others sounding like theirs ("Cloud Code"
/// for "Claude Code", but not "Claude kann").
fn keeps_a_word(words: &[&str], replacement: &str) -> bool {
    let parts: Vec<String> = replacement
        .split_whitespace()
        .map(build_match_key)
        .collect();
    let heard: Vec<String> = words.iter().map(|w| build_match_key(w)).collect();
    parts.len() > 1
        && parts.len() == heard.len()
        && heard.iter().zip(&parts).any(|(h, p)| h == p)
        && heard
            .iter()
            .zip(&parts)
            .all(|(h, p)| h == p || (supports_soundex(h) && supports_soundex(p) && soundex(h, p)))
}

/// Words the user's vocabulary may swap into a dictation by sound and
/// spelling. Vocabulary and learned words count only from 6 letters: shorter
/// ones overwrite normal words (a 4-letter word turned "mit" into "Meta" 28
/// times in 36 real dictations, 2026-11-24). `custom_words` (Advanced) are
/// taken as they are. `apply_custom_words` then drops ordinary and inflected
/// words from the list (`is_swap_target`).
pub fn swap_words(custom: &[String], vocabulary: &[String], learned: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |w: &str| {
        let w = w.trim();
        if !w.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(w)) {
            out.push(w.to_string());
        }
    };
    for w in custom {
        push(w);
    }
    for w in vocabulary.iter().chain(learned) {
        if build_match_key(w).chars().count() >= 6 {
            push(w);
        }
    }
    out
}

/// Replaces each exact "heard as" form (one to three words, any case) with
/// its word, keeping the punctuation around it: "läuft auf Fassel." →
/// "läuft auf Vercel.".
pub fn apply_heard_as(text: &str, pairs: &[(String, String)]) -> String {
    let keys: Vec<(Vec<String>, &str)> = pairs
        .iter()
        .map(|(heard, word)| {
            (
                heard
                    .split_whitespace()
                    .map(build_match_key)
                    .collect::<Vec<_>>(),
                word.as_str(),
            )
        })
        .filter(|(k, w)| {
            !k.is_empty() && k.len() <= 3 && k.iter().all(|p| !p.is_empty()) && !w.is_empty()
        })
        .collect();
    if keys.is_empty() {
        return text.to_string();
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    let mut i = 0;
    'next: while i < words.len() {
        for (key, word) in &keys {
            let n = key.len();
            if i + n > words.len() {
                continue;
            }
            let span = &words[i..i + n];
            // No match across punctuation inside the span.
            if span[..n - 1]
                .iter()
                .any(|w| !extract_punctuation(w).1.is_empty())
            {
                continue;
            }
            if span
                .iter()
                .map(|w| build_match_key(w))
                .eq(key.iter().cloned())
            {
                let (prefix, _) = extract_punctuation(span[0]);
                let (_, suffix) = extract_punctuation(span[n - 1]);
                out.push(format!("{prefix}{word}{suffix}"));
                i += n;
                continue 'next;
            }
        }
        out.push(words[i].to_string());
        i += 1;
    }
    out.join(" ")
}

/// Preserves the case pattern of the original word when applying a replacement
fn preserve_case_pattern(original: &str, replacement: &str) -> String {
    if original.chars().all(|c| c.is_uppercase()) {
        replacement.to_uppercase()
    } else if original.chars().next().is_some_and(|c| c.is_uppercase()) {
        let mut chars: Vec<char> = replacement.chars().collect();
        if let Some(first_char) = chars.get_mut(0) {
            *first_char = first_char.to_uppercase().next().unwrap_or(*first_char);
        }
        chars.into_iter().collect()
    } else {
        replacement.to_string()
    }
}

/// Extracts punctuation prefix and suffix from a word
fn extract_punctuation(word: &str) -> (&str, &str) {
    // String slices use byte offsets. Derive both boundaries from char_indices
    // so multibyte punctuation such as `。` and `「」` can never be split.
    let prefix_end = word
        .char_indices()
        .find(|(_, c)| c.is_alphanumeric())
        .map(|(index, _)| index)
        .unwrap_or(word.len());
    let suffix_start = word
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_alphanumeric())
        .map(|(index, c)| index + c.len_utf8())
        .unwrap_or(0);

    let prefix = if prefix_end > 0 {
        &word[..prefix_end]
    } else {
        ""
    };

    let suffix = if suffix_start < word.len() {
        &word[suffix_start..]
    } else {
        ""
    };

    (prefix, suffix)
}

/// Evidence for the language of the text being cleaned.
///
/// This intentionally describes the transcription output, not Sokki's UI
/// language. Unknown output languages fail closed: built-in filler removal is
/// skipped rather than applying a language profile speculatively.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutputLanguageEvidence {
    UserSelected(String),
    ModelConstrained(String),
    /// The transcription model itself identified the language (audio-based
    /// LID, e.g. Whisper in auto mode).
    ModelDetected(String),
    /// Sokki's spoken-language detector picked it, and the model ran with it.
    Detected(String),
    /// Detected from the transcribed text with high confidence, constrained to
    /// the model's supported languages. Weakest accepted evidence.
    TextDetected(String),
    TranslatedToEnglish,
    Unknown,
}

impl OutputLanguageEvidence {
    pub(crate) fn language(&self) -> Option<&str> {
        match self {
            Self::UserSelected(language)
            | Self::ModelConstrained(language)
            | Self::ModelDetected(language)
            | Self::Detected(language)
            | Self::TextDetected(language) => Some(language),
            Self::TranslatedToEnglish => Some("en"),
            Self::Unknown => None,
        }
    }
}

/// Filler tokens that are not lexical words in any language Sokki's models can
/// output, so removing them cannot corrupt text regardless of the (possibly
/// unknown) output language. Kept deliberately conservative: anything that is a
/// real word somewhere ("um" pt/de, "ha" es, "ah"/"eh" interjections, "mm"
/// millimetres) belongs in the language-gated lists instead.
///
/// The hummed "yes" ("Mm-hmm", "Mhm") goes too: speech models write it for a
/// listener's backchannel, and in a meeting it made up a line of its own for
/// every 30 of a two-person German meeting (Parakeet Ultra and Cohere 2,
/// docs/research/transcription-quality-2026-12.md). The hyphenated forms come
/// before "hmm", or "Mm-hmm" would leave "Mm-".
const UNIVERSAL_FILLER_WORDS: &[&str] = &[
    "mm-hmm", "mm-hm", "mhm", "mhmm", "mmh", "hmhm", "uh", "uhm", "umm", "uhh", "uhhh", "ehh",
    "ehm", "ahm", "hmm", "hm", "mmm", "хм", "ммм",
];

/// Filler words that are only safe to remove with evidence for the output
/// language, because the same token is a real word elsewhere (e.g. Portuguese
/// "um" = "a/an", German "um" = "at/around", Spanish "ha" = "has").
fn gated_filler_words_for_language(lang: &str) -> &'static [&'static str] {
    let base_lang = lang.split(&['-', '_'][..]).next().unwrap_or(lang);

    match base_lang {
        "en" => &["um", "ah", "eh"],
        "de" => &["äh", "ähm"],
        "fr" => &["euh"],
        _ => &[],
    }
}

static MULTI_SPACE_PATTERN: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s{2,}").unwrap());

/// Collapses repeated words (3+ repetitions) to a single instance.
/// E.g., "wh wh wh wh" -> "wh", "I I I I" -> "I"
fn collapse_stutters(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return text.to_string();
    }

    let mut result: Vec<&str> = Vec::new();
    let mut i = 0;

    while i < words.len() {
        let word = words[i];
        let word_lower = word.to_lowercase();

        if word_lower.chars().all(|c| c.is_alphabetic()) {
            // Count consecutive repetitions (case-insensitive)
            let mut count = 1;
            while i + count < words.len() && words[i + count].to_lowercase() == word_lower {
                count += 1;
            }

            // If 3+ repetitions, collapse to single instance
            if count >= 3 {
                result.push(word);
                i += count;
            } else {
                result.push(word);
                i += 1;
            }
        } else {
            result.push(word);
            i += 1;
        }
    }

    result.join(" ")
}

/// Whether a word appended to `kept` would open a sentence: nothing but
/// whitespace so far, or the last visible character ends a sentence.
fn opens_sentence(kept: &str) -> bool {
    kept.trim_end()
        .chars()
        .next_back()
        .is_none_or(|c| matches!(c, '.' | '!' | '?' | '…'))
}

/// Appends `segment` to `kept`. While `capital_owed` is set, the first
/// alphanumeric character of `segment` is uppercased and the debt is settled.
fn push_restoring_capital(kept: &mut String, segment: &str, capital_owed: &mut bool) {
    if *capital_owed {
        if let Some((index, first)) = segment.char_indices().find(|(_, c)| c.is_alphanumeric()) {
            *capital_owed = false;
            kept.push_str(&segment[..index]);
            kept.extend(first.to_uppercase());
            kept.push_str(&segment[index + first.len_utf8()..]);
            return;
        }
    }
    kept.push_str(segment);
}

/// Deletes every match of one filler pattern. A capitalized filler that opened
/// a sentence hands its capital to the word that takes its place, so
/// "Um, so I think" becomes "So I think" rather than "so I think".
fn remove_filler_matches(text: &str, pattern: &Regex) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut resume = 0;
    let mut capital_owed = false;

    for filler in pattern.find_iter(text) {
        push_restoring_capital(&mut kept, &text[resume..filler.start()], &mut capital_owed);
        let capitalized = filler.as_str().starts_with(char::is_uppercase);
        capital_owed |= capitalized && opens_sentence(&kept);
        resume = filler.end();
    }
    push_restoring_capital(&mut kept, &text[resume..], &mut capital_owed);

    kept
}

/// Removes filler words from transcription output when enabled.
///
/// Built-in removal is two-tiered: [`UNIVERSAL_FILLER_WORDS`] apply regardless
/// of language evidence, while [`gated_filler_words_for_language`] tokens are
/// only removed when the output language is known. A custom list is an
/// explicit user override and replaces both tiers without requiring language
/// evidence. `Some(empty vec)` disables removal, preserving the legacy
/// power-user setting. The master toggle takes precedence over both built-in
/// and custom lists.
///
/// # Arguments
/// * `text` - The raw transcription text to filter
/// * `language` - Evidence for the language of the transcription output
/// * `custom_filler_words` - Optional user-provided filler word list. `Some(vec)` overrides
///   language defaults; `Some(empty vec)` disables filtering; `None` uses language defaults.
/// * `enabled` - Whether filler-word removal is enabled
///
/// # Returns
/// The text with configured filler words removed
pub fn remove_filler_words(
    text: &str,
    language: &OutputLanguageEvidence,
    custom_filler_words: &Option<Vec<String>>,
    enabled: bool,
) -> String {
    if !enabled {
        return text.to_string();
    }

    // Build filler patterns from custom list or the built-in tiers
    let patterns: Vec<Regex> = match custom_filler_words {
        Some(words) => words
            .iter()
            .filter_map(|word| Regex::new(&format!(r"(?i)\b{}\b[,.]?", regex::escape(word))).ok())
            .collect(),
        None => UNIVERSAL_FILLER_WORDS
            .iter()
            .chain(
                language
                    .language()
                    .map(gated_filler_words_for_language)
                    .unwrap_or_default(),
            )
            .map(|word| Regex::new(&format!(r"(?i)\b{}\b[,.]?", regex::escape(word))).unwrap())
            .collect(),
    };

    // Remove filler words
    let mut filtered = text.to_string();
    for pattern in &patterns {
        filtered = remove_filler_matches(&filtered, pattern);
    }

    filtered
}

/// Applies non-filler transcription cleanup.
///
/// Kept separate from [`remove_filler_words`] so disabling filler deletion
/// does not also disable the existing repeated-word and whitespace cleanup.
pub fn normalize_transcription_output(text: &str) -> String {
    let mut normalized = collapse_stutters(text);

    // Clean up multiple spaces to single space
    normalized = MULTI_SPACE_PATTERN
        .replace_all(&normalized, " ")
        .to_string();

    // Trim leading/trailing whitespace
    normalized.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Knows no words: only the swap's own rules apply.
    struct NoWords;
    impl Dictionary for NoWords {
        fn spellings(&self, _: &str) -> Vec<String> {
            Vec::new()
        }
    }

    /// A made-up dictionary: lower-case key -> spellings.
    struct Words(HashMap<String, Vec<String>>);
    impl Words {
        fn of(spellings: &[&str]) -> Words {
            let mut map: HashMap<String, Vec<String>> = HashMap::new();
            for s in spellings {
                map.entry(s.to_lowercase()).or_default().push(s.to_string());
            }
            Words(map)
        }
    }
    impl Dictionary for Words {
        fn spellings(&self, word: &str) -> Vec<String> {
            self.0
                .get(&word.to_lowercase())
                .cloned()
                .unwrap_or_default()
        }
    }

    #[test]
    fn swap_never_replaces_a_real_word() {
        let words = vec!["Kolibrix".to_string()];
        let dictionary = Words::of(&["Kolibri", "der", "fliegt"]);
        // Without the dictionary the real word goes too (the bug).
        assert_eq!(
            apply_custom_words("der Kolibri fliegt, Colibrix kommt", &words, 0.18, &NoWords),
            "der Kolibrix fliegt, Kolibrix kommt"
        );
        assert_eq!(
            apply_custom_words(
                "der Kolibri fliegt, Colibrix kommt",
                &words,
                0.18,
                &dictionary
            ),
            "der Kolibri fliegt, Kolibrix kommt"
        );
        // Its spelling may still change.
        assert_eq!(
            apply_custom_words("ein kolibrix", &words, 0.18, &dictionary),
            "ein Kolibrix"
        );
    }

    #[test]
    fn swap_fixes_a_name_of_several_words_by_its_wrong_word() {
        let words = vec!["Tarnis Kode".to_string()];
        let dictionary = Words::of(&["Tarnes", "kode", "the", "session"]);
        assert_eq!(
            apply_custom_words("the Tarnes Kode session", &words, 0.18, &dictionary),
            "the Tarnis Kode session"
        );
    }

    #[test]
    fn ordinary_and_inflected_entries_replace_nothing() {
        let dictionary = Words::of(&["Brannwicker", "zelt", "marke", "zelte", "marken"]);
        for entry in ["onboardingz", "Brannwickerin", "Zelt Marke", "Zelt-Marke"] {
            assert!(!is_swap_target(&dictionary, entry), "{entry}");
        }
        assert!(is_swap_target(&dictionary, "Tarnisio"));
        assert!(is_swap_target(&dictionary, "iPhone"));
        let words: Vec<String> = ["onboardingz", "Brannwickerin", "Zelt Marke"]
            .iter()
            .map(|w| w.to_string())
            .collect();
        let text = "das onboarding mit Brannwickern und Zelte Marken";
        assert_eq!(apply_custom_words(text, &words, 0.18, &dictionary), text);
    }

    #[test]
    fn koelner_codes_like_soundex_cannot() {
        assert_eq!(koelner("kalvoran"), "45376");
        assert_eq!(koelner("colvoran"), "45376");
        assert_eq!(koelner("muller"), koelner("mueller"));
        assert_eq!(koelner(""), "");
        let words = vec!["Kalvoran".to_string()];
        // C/K: Soundex alone misses it (C416 vs K416), and 2 of 8 letters
        // differ.
        assert_eq!(
            apply_custom_words("mit Colvoran", &words, 0.18, &NoWords),
            "mit Kalvoran"
        );
    }

    #[test]
    fn name_of_several_words_does_not_take_a_neighbour() {
        let words = vec!["Tarnis Kode".to_string()];
        let dictionary = Words::of(&["Tarnis", "kann", "das"]);
        let text = "Tarnis kann das";
        assert_eq!(apply_custom_words(text, &words, 0.18, &dictionary), text);
    }

    #[test]
    fn swap_keeps_much_shorter_words() {
        // "ski" sounds like "Sokki" (Soundex S200) but is 3 of its 5 letters.
        let words = vec!["Sokki".to_string()];
        assert_eq!(
            apply_custom_words("we go ski today", &words, 0.18, &NoWords),
            "we go ski today"
        );
        assert_eq!(
            apply_custom_words("we use Sokky today", &words, 0.18, &NoWords),
            "we use Sokki today"
        );
    }

    /// Exercise the complete cleanup sequence with an explicitly selected
    /// language. Individual tests below predate the split between filler
    /// removal and non-filler normalization.
    fn filter_transcription_output(
        text: &str,
        language: &str,
        custom_filler_words: &Option<Vec<String>>,
    ) -> String {
        let language = OutputLanguageEvidence::UserSelected(language.to_string());
        let filtered = remove_filler_words(text, &language, custom_filler_words, true);
        normalize_transcription_output(&filtered)
    }

    #[test]
    fn test_apply_custom_words_exact_match() {
        let text = "hello world";
        let custom_words = vec!["Hello".to_string(), "World".to_string()];
        let result = apply_custom_words(text, &custom_words, 0.5, &NoWords);
        assert_eq!(result, "Hello World");
    }

    #[test]
    fn test_apply_custom_words_fuzzy_match() {
        let text = "helo wrold";
        let custom_words = vec!["Hello".to_string(), "World".to_string()];
        let result = apply_custom_words(text, &custom_words, 0.5, &NoWords);
        assert_eq!(result, "Hello World");
    }

    #[test]
    fn test_preserve_case_pattern() {
        assert_eq!(preserve_case_pattern("HELLO", "world"), "WORLD");
        assert_eq!(preserve_case_pattern("Hello", "world"), "World");
        assert_eq!(preserve_case_pattern("hello", "WORLD"), "WORLD");
    }

    #[test]
    fn test_extract_punctuation() {
        assert_eq!(extract_punctuation("hello"), ("", ""));
        assert_eq!(extract_punctuation("!hello?"), ("!", "?"));
        assert_eq!(extract_punctuation("...hello..."), ("...", "..."));
    }

    #[test]
    fn test_extract_punctuation_uses_unicode_boundaries() {
        assert_eq!(extract_punctuation("你好。"), ("", "。"));
        assert_eq!(extract_punctuation("「你好」"), ("「", "」"));
        assert_eq!(extract_punctuation("你好！"), ("", "！"));
    }

    #[test]
    fn test_empty_custom_words() {
        let text = "hello world";
        let custom_words = vec![];
        let result = apply_custom_words(text, &custom_words, 0.5, &NoWords);
        assert_eq!(result, "hello world");
    }

    #[test]
    fn test_filter_filler_words() {
        let text = "So uhm I was thinking uh about this";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "So I was thinking about this");
    }

    #[test]
    fn test_filter_filler_words_case_insensitive() {
        let text = "UHM this is UH a test";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "This is a test");
    }

    #[test]
    fn test_filter_filler_words_with_punctuation() {
        let text = "Well, uhm, I think, uh. that's right";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "Well, I think, that's right");
    }

    #[test]
    fn test_filter_cleans_whitespace() {
        let text = "Hello    world   test";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "Hello world test");
    }

    #[test]
    fn test_filter_trims() {
        let text = "  Hello world  ";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "Hello world");
    }

    #[test]
    fn test_filter_combined() {
        let text = "  Uhm, so I was, uh, thinking about this  ";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "So I was, thinking about this");
    }

    #[test]
    fn test_filter_leading_filler_keeps_sentence_capital() {
        let result = filter_transcription_output("Um, so I think we should ship it.", "en", &None);
        assert_eq!(result, "So I think we should ship it.");

        let result = filter_transcription_output("That works. Um, let me check.", "en", &None);
        assert_eq!(result, "That works. Let me check.");

        // Mid-sentence there is no capital to hand over.
        let result = filter_transcription_output("He said, Um, not today.", "en", &None);
        assert_eq!(result, "He said, not today.");
    }

    #[test]
    fn test_filter_preserves_valid_text() {
        let text = "This is a completely normal sentence.";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "This is a completely normal sentence.");
    }

    #[test]
    fn test_filter_stutter_collapse() {
        let text = "w wh wh wh wh wh wh wh wh wh why";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "w wh why");
    }

    #[test]
    fn test_filter_stutter_short_words() {
        let text = "I I I I think so so so so";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "I think so");
    }

    #[test]
    fn test_filter_stutter_longer_words() {
        let text = "Check data doc doc doc doc documentation.";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "Check data doc documentation.");
    }

    #[test]
    fn test_filter_stutter_mixed_case() {
        let text = "No NO no NO no";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "No");
    }

    #[test]
    fn test_filter_stutter_preserves_two_repetitions() {
        let text = "no no is fine";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "no no is fine");
    }

    #[test]
    fn test_filter_english_removes_um() {
        let text = "um I think um this is good";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "I think this is good");
    }

    #[test]
    fn test_filter_portuguese_preserves_um() {
        // "um" means "a/an" in Portuguese
        let text = "um gato bonito";
        let result = filter_transcription_output(text, "pt", &None);
        assert_eq!(result, "um gato bonito");
    }

    #[test]
    fn test_filter_spanish_preserves_ha() {
        // "ha" means "has" in Spanish
        let text = "ha sido un buen día";
        let result = filter_transcription_output(text, "es", &None);
        assert_eq!(result, "ha sido un buen día");
    }

    #[test]
    fn test_filter_language_code_with_region() {
        // "pt-BR" should normalize to "pt"
        let text = "um gato bonito";
        let result = filter_transcription_output(text, "pt-BR", &None);
        assert_eq!(result, "um gato bonito");
    }

    #[test]
    fn test_filter_custom_filler_words_override() {
        let custom = Some(vec!["okay".to_string(), "right".to_string()]);
        let text = "okay so I think right this works";
        let result = filter_transcription_output(text, "en", &custom);
        assert_eq!(result, "so I think this works");
    }

    #[test]
    fn test_filter_custom_filler_words_empty_disables() {
        let custom = Some(vec![]);
        let text = "So uhm I was thinking uh about this";
        let result = filter_transcription_output(text, "en", &custom);
        // No filler words removed since custom list is empty
        assert_eq!(result, "So uhm I was thinking uh about this");
    }

    #[test]
    fn test_filter_hummed_yes_goes_whole() {
        assert_eq!(filter_transcription_output("Mm-hmm.", "de", &None), "");
        assert_eq!(filter_transcription_output("Mhm, genau.", "de", &None), "Genau.");
        assert_eq!(
            filter_transcription_output("Okay. Mm-hmm. Das passt.", "xx", &None),
            "Okay. Das passt."
        );
    }

    #[test]
    fn test_filter_unknown_language_still_removes_universal_fillers() {
        let text = "uh I think uhm this works";
        let result = filter_transcription_output(text, "xx", &None);
        assert_eq!(result, "I think this works");
    }

    #[test]
    fn test_filter_unknown_language_does_not_remove_um() {
        let text = "um I think this works";
        let result = filter_transcription_output(text, "xx", &None);
        assert_eq!(result, "um I think this works");
    }

    #[test]
    fn test_filter_unknown_evidence_removes_universal_keeps_gated() {
        let filtered = remove_filler_words(
            "uhh bueno hmm creo que um ha llegado",
            &OutputLanguageEvidence::Unknown,
            &None,
            true,
        );
        assert_eq!(
            normalize_transcription_output(&filtered),
            "bueno creo que um ha llegado"
        );

        let cyrillic = remove_filler_words(
            "хм я думаю ммм это работает",
            &OutputLanguageEvidence::Unknown,
            &None,
            true,
        );
        assert_eq!(
            normalize_transcription_output(&cyrillic),
            "я думаю это работает"
        );
    }

    #[test]
    fn test_filter_german_gated_fillers_require_evidence() {
        let text = "äh ich glaube ähm das passt";

        let unknown = remove_filler_words(text, &OutputLanguageEvidence::Unknown, &None, true);
        assert_eq!(normalize_transcription_output(&unknown), text);

        let result = filter_transcription_output(text, "de", &None);
        assert_eq!(result, "ich glaube das passt");
    }

    #[test]
    fn test_filter_preserves_millimetre_unit() {
        // "mm" was removed from the filler lists because it eats units.
        let text = "the screw is 5 mm long";
        let result = filter_transcription_output(text, "en", &None);
        assert_eq!(result, "the screw is 5 mm long");
    }

    #[test]
    fn test_filter_detected_evidence_unlocks_gated_fillers() {
        let model = remove_filler_words(
            "um I think this works",
            &OutputLanguageEvidence::ModelDetected("en".to_string()),
            &None,
            true,
        );
        assert_eq!(normalize_transcription_output(&model), "I think this works");

        let text = remove_filler_words(
            "euh je pense que ça marche",
            &OutputLanguageEvidence::TextDetected("fr".to_string()),
            &None,
            true,
        );
        assert_eq!(
            normalize_transcription_output(&text),
            "je pense que ça marche"
        );
    }

    #[test]
    fn test_filter_master_toggle_disables_custom_and_builtin_removal() {
        let text = "um customword I think";
        let language = OutputLanguageEvidence::UserSelected("en".to_string());
        let custom = Some(vec!["customword".to_string()]);

        let result = remove_filler_words(text, &language, &custom, false);

        assert_eq!(result, text);
    }

    #[test]
    fn test_filter_custom_words_apply_without_language_evidence() {
        let custom = Some(vec!["customword".to_string()]);
        let text = "customword should be removed but um should remain";

        let filtered = remove_filler_words(text, &OutputLanguageEvidence::Unknown, &custom, true);
        let result = normalize_transcription_output(&filtered);

        assert_eq!(result, "should be removed but um should remain");
    }

    #[test]
    fn test_correct_word_keeps_its_neighbour() {
        let words = vec!["Kubernetes".to_string()];
        assert_eq!(
            apply_custom_words(
                "We moved the pipeline to Kubernetes last week.",
                &words,
                0.18,
                &NoWords
            ),
            "We moved the pipeline to Kubernetes last week."
        );
        // A real two-word mishearing still joins.
        let words = vec!["Claude Code".to_string()];
        assert_eq!(
            apply_custom_words("The Claude code session", &words, 0.18, &NoWords),
            "The Claude Code session"
        );
    }

    #[test]
    fn test_swap_words_keeps_short_vocabulary_out() {
        let custom = vec!["Sokki".to_string()];
        let vocabulary = vec![
            "Meta".to_string(),
            "Brannwick".to_string(),
            "Lead".to_string(),
        ];
        let learned = vec!["Tarnisio".to_string(), "brannwick".to_string()];
        assert_eq!(
            swap_words(&custom, &vocabulary, &learned),
            vec!["Sokki", "Brannwick", "Tarnisio"]
        );
    }

    #[test]
    fn test_apply_heard_as() {
        let pairs = vec![
            ("Fassel".to_string(), "Vercel".to_string()),
            ("off dar".to_string(), "OVDA".to_string()),
        ];
        assert_eq!(
            apply_heard_as("Das läuft auf Fassel. Die Off-Dar Kampagne", &pairs),
            "Das läuft auf Vercel. Die Off-Dar Kampagne"
        );
        assert_eq!(
            apply_heard_as("wegen der off dar, Kampagne", &pairs),
            "wegen der OVDA, Kampagne"
        );
        // Not across a comma, not inside a word.
        assert_eq!(
            apply_heard_as("off, dar Fasseln", &pairs),
            "off, dar Fasseln"
        );
        assert_eq!(apply_heard_as("nichts", &[]), "nichts");
    }

    #[test]
    fn test_apply_custom_words_ngram_two_words() {
        let text = "il cui nome è Charge B, che permette";
        let custom_words = vec!["ChargeBee".to_string()];
        let result = apply_custom_words(text, &custom_words, 0.5, &NoWords);
        assert!(result.contains("ChargeBee,"), "unexpected result: {result}");
        assert!(!result.contains("Charge B"));
    }

    #[test]
    fn test_apply_custom_words_ngram_three_words() {
        let text = "use Chat G P T for this";
        let custom_words = vec!["ChatGPT".to_string()];
        let result = apply_custom_words(text, &custom_words, 0.5, &NoWords);
        assert!(result.contains("ChatGPT"));
    }

    #[test]
    fn test_apply_custom_words_prefers_longer_ngram() {
        let text = "Open AI GPT model";
        let custom_words = vec!["OpenAI".to_string(), "GPT".to_string()];
        let result = apply_custom_words(text, &custom_words, 0.5, &NoWords);
        assert_eq!(result, "OpenAI GPT model");
    }

    #[test]
    fn test_apply_custom_words_ngram_preserves_case() {
        let text = "CHARGE B is great";
        let custom_words = vec!["ChargeBee".to_string()];
        let result = apply_custom_words(text, &custom_words, 0.5, &NoWords);
        assert!(result.contains("CHARGEBEE"));
    }

    #[test]
    fn test_apply_custom_words_ngram_with_spaces_in_custom() {
        // Custom word with space should also match against split words
        let text = "using Mac Book Pro";
        let custom_words = vec!["MacBook Pro".to_string()];
        let result = apply_custom_words(text, &custom_words, 0.5, &NoWords);
        assert_eq!(result, "using MacBook Pro");
    }

    #[test]
    fn test_apply_custom_words_trailing_number_not_doubled() {
        // Verify that trailing non-alpha chars (like numbers) aren't double-counted
        // between build_ngram stripping them and extract_punctuation capturing them
        let text = "use GPT4 for this";
        let custom_words = vec!["GPT-4".to_string()];
        let result = apply_custom_words(text, &custom_words, 0.5, &NoWords);
        // Should NOT produce "GPT-44" (double-counting the trailing 4)
        assert!(
            !result.contains("GPT-44"),
            "got double-counted result: {}",
            result
        );
    }

    #[test]
    fn test_apply_custom_words_matches_ampersand_word() {
        let text = "send it to RD for review";
        let custom_words = vec!["R&D".to_string()];
        let result = apply_custom_words(text, &custom_words, 0.18, &NoWords);
        assert_eq!(result, "send it to R&D for review");
    }

    #[test]
    fn test_apply_custom_words_matches_spoken_ampersand_word() {
        let text = "send it to R and D for review";
        let custom_words = vec!["R&D".to_string()];
        let result = apply_custom_words(text, &custom_words, 0.18, &NoWords);
        assert_eq!(result, "send it to R&D for review");
    }

    #[test]
    fn test_apply_custom_words_preserves_ampersand_word() {
        let text = "send it to R&D for review";
        let custom_words = vec!["R&D".to_string()];
        let result = apply_custom_words(text, &custom_words, 0.18, &NoWords);
        assert_eq!(result, "send it to R&D for review");
    }

    #[test]
    fn test_apply_custom_words_handles_unicode_punctuation() {
        let text = "「Sokky。」";
        let custom_words = vec!["Sokki".to_string()];
        let result = apply_custom_words(text, &custom_words, 0.5, &NoWords);
        assert_eq!(result, "「Sokki。」");
    }

    #[test]
    fn test_apply_custom_words_skips_cjk_fuzzy_matching() {
        let text = "你好。";
        let custom_words = vec!["你号".to_string()];
        let result = apply_custom_words(text, &custom_words, 1.0, &NoWords);
        assert_eq!(result, text);
    }
}
