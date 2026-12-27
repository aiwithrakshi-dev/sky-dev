//! What tokens cost, for providers that do not report it.

use serde::{Deserialize, Serialize};

use crate::{ProviderId, Usage};

/// When the prices below were read from the providers' price pages.
pub const PRICES_FROM: &str = "24 December 2026";

/// Dollars for a million tokens.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    pub input: f64,
    pub output: f64,
    pub cached_input: f64,
    pub cache_write: f64,
}

impl Price {
    const fn new(input: f64, output: f64, cached_input: f64, cache_write: f64) -> Self {
        Self {
            input,
            output,
            cached_input,
            cache_write,
        }
    }

    /// The standard price of a model, if it is known. Some models cost more
    /// for prompts over 100,000 tokens, which this leaves out.
    pub(crate) fn of(provider: ProviderId, model: &str) -> Option<Self> {
        let table = match provider {
            ProviderId::Anthropic => ANTHROPIC,
            ProviderId::OpenAi => OPENAI,
            ProviderId::OpenRouter | ProviderId::ElevenLabs | ProviderId::Compatible => {
                return None;
            }
        };
        table
            .iter()
            .find(|(name, _)| {
                model
                    .strip_prefix(name)
                    // Dated versions cost the same: `gpt-5.2-2025-12-11`.
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with("-20"))
            })
            .map(|(_, price)| *price)
    }
}

impl Usage {
    #[must_use]
    pub fn total_input(&self) -> u64 {
        self.input + self.cached_input + self.cache_write
    }

    /// What this cost, in billionths of a dollar. `None` if nobody knows.
    #[must_use]
    pub fn nanodollars(&self, price: Option<Price>) -> Option<u64> {
        let dollars = self.reported_cost.or_else(|| {
            let price = price?;
            let millions = |tokens: u64| tokens as f64 / 1e6;
            Some(
                millions(self.input) * price.input
                    + millions(self.cached_input) * price.cached_input
                    + millions(self.cache_write) * price.cache_write
                    + millions(self.output) * price.output,
            )
        })?;
        Some((dollars.max(0.0) * 1e9).round() as u64)
    }
}

/// <https://platform.claude.com/docs/en/about-claude/pricing>
const ANTHROPIC: &[(&str, Price)] = &[
    ("claude-fable-5-2", Price::new(8.0, 40.0, 0.2, 10.0)),
    ("claude-mythos-5-2", Price::new(8.0, 40.0, 0.2, 10.0)),
    ("claude-fable-5-1", Price::new(10.0, 50.0, 0.25, 12.5)),
    ("claude-mythos-5-1", Price::new(10.0, 50.0, 0.25, 12.5)),
    ("claude-fable-5", Price::new(10.0, 50.0, 1.0, 12.5)),
    ("claude-mythos-5", Price::new(10.0, 50.0, 1.0, 12.5)),
    ("claude-opus-5-6", Price::new(4.0, 20.0, 0.2, 5.0)),
    ("claude-opus-5-5", Price::new(4.0, 20.0, 0.2, 5.0)),
    ("claude-opus-5", Price::new(5.0, 25.0, 0.5, 6.25)),
    ("claude-opus-4-8", Price::new(5.0, 25.0, 0.5, 6.25)),
    ("claude-opus-4-7", Price::new(5.0, 25.0, 0.5, 6.25)),
    ("claude-opus-4-6", Price::new(5.0, 25.0, 0.5, 6.25)),
    ("claude-opus-4-5", Price::new(5.0, 25.0, 0.5, 6.25)),
    ("claude-sonnet-5-6", Price::new(2.0, 10.0, 0.1, 2.5)),
    ("claude-sonnet-5-5", Price::new(2.0, 10.0, 0.1, 2.5)),
    ("claude-sonnet-5", Price::new(2.0, 10.0, 0.2, 2.5)),
    ("claude-sonnet-4-6", Price::new(3.0, 15.0, 0.3, 3.75)),
    ("claude-haiku-5-5", Price::new(0.1, 0.5, 0.01, 0.125)),
    ("claude-haiku-4-5", Price::new(1.0, 5.0, 0.1, 1.25)),
];

/// <https://developers.openai.com/api/docs/pricing>. Where no price is given
/// for writing to the cache, writing costs the same as input.
const OPENAI: &[(&str, Price)] = &[
    ("gpt-6.3-astra", Price::new(8.0, 40.0, 0.4, 10.0)),
    ("gpt-6.2-astra", Price::new(8.0, 40.0, 0.4, 10.0)),
    ("gpt-6-astra", Price::new(10.0, 50.0, 1.0, 12.5)),
    ("gpt-6.2-sol", Price::new(2.0, 10.0, 0.1, 2.5)),
    ("gpt-6.1-sol", Price::new(2.0, 10.0, 0.1, 2.5)),
    ("gpt-6-sol", Price::new(2.0, 10.0, 0.2, 2.5)),
    ("gpt-6.1-terra", Price::new(1.0, 5.0, 0.05, 1.25)),
    ("gpt-6-luna", Price::new(0.1, 0.5, 0.01, 0.125)),
    ("gpt-5.6-sol", Price::new(5.0, 30.0, 0.5, 6.25)),
    ("gpt-5.6-terra", Price::new(2.0, 12.0, 0.2, 2.5)),
    ("gpt-5.6-luna", Price::new(0.2, 1.2, 0.02, 0.25)),
    ("gpt-5.5", Price::new(5.0, 30.0, 0.5, 5.0)),
    ("gpt-5.4", Price::new(2.5, 15.0, 0.25, 2.5)),
    ("gpt-5.4-mini", Price::new(0.75, 4.5, 0.075, 0.75)),
    ("gpt-5.4-nano", Price::new(0.2, 1.25, 0.02, 0.2)),
    ("gpt-5.2", Price::new(1.75, 14.0, 0.175, 1.75)),
    ("gpt-5.1", Price::new(1.25, 10.0, 0.125, 1.25)),
    ("gpt-4.1", Price::new(2.0, 8.0, 0.5, 2.0)),
    ("gpt-4.1-mini", Price::new(0.4, 1.6, 0.1, 0.4)),
    ("gpt-4o", Price::new(2.5, 10.0, 1.25, 2.5)),
    ("gpt-4o-mini", Price::new(0.15, 0.6, 0.075, 0.15)),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similar_names_are_not_confused() {
        let input = |model| Price::of(ProviderId::OpenAi, model).map(|price| price.input);
        assert_eq!(input("gpt-4o"), Some(2.5));
        assert_eq!(input("gpt-4o-mini"), Some(0.15));
        assert_eq!(input("gpt-4o-2024-11-20"), Some(2.5));
        assert_eq!(input("gpt-5.4-pro"), None);
        assert_eq!(input("gpt-4o-transcribe"), None);
        assert_eq!(Price::of(ProviderId::Compatible, "gpt-4o"), None);
        let dated = Price::of(ProviderId::Anthropic, "claude-haiku-4-5-20251001");
        assert_eq!(dated.map(|price| price.output), Some(5.0));
    }

    #[test]
    fn cost_counts_each_kind_of_token() {
        let usage = Usage {
            input: 1000,
            cached_input: 10_000,
            cache_write: 2000,
            output: 100,
            reported_cost: None,
        };
        let price = Price::of(ProviderId::Anthropic, "claude-opus-5-6");
        // 0.004 + 0.002 + 0.010 + 0.002 dollars.
        assert_eq!(usage.nanodollars(price), Some(18_000_000));
        assert_eq!(usage.nanodollars(None), None);
        assert_eq!(usage.total_input(), 13_000);
    }

    #[test]
    fn a_cost_the_provider_reports_wins() {
        let usage = Usage {
            input: 1000,
            reported_cost: Some(0.5),
            ..Usage::default()
        };
        let price = Some(Price::new(1.0, 1.0, 1.0, 1.0));
        assert_eq!(usage.nanodollars(price), Some(500_000_000));
    }
}
