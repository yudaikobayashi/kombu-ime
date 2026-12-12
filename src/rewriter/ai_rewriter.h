// Copyright 2026 Yudai Kobayashi
// SPDX-License-Identifier: MIT

// AI (local LLM) based candidate reranker.
//
// Sends the reading of the whole conversion (in Katakana) together with the
// preceding context to a local llama-server running a zenz model, and moves
// the candidates that match the model output to the top of each segment.
// When the server is not reachable or too slow, nothing is changed.

#ifndef MOZC_REWRITER_AI_REWRITER_H_
#define MOZC_REWRITER_AI_REWRITER_H_

#include <optional>
#include <string>
#include <utility>
#include <vector>

#include "absl/base/thread_annotations.h"
#include "absl/synchronization/mutex.h"
#include "absl/time/time.h"

#include "absl/strings/string_view.h"
#include "converter/segments.h"
#include "dictionary/dictionary_interface.h"
#include "request/conversion_request.h"
#include "rewriter/rewriter_interface.h"

namespace mozc {

class AiRewriter : public RewriterInterface {
 public:
  AiRewriter() = default;
  // `dictionary` is used to find typing mistakes (may be nullptr).
  explicit AiRewriter(const dictionary::DictionaryInterface* dictionary)
      : dictionary_(dictionary) {}

  int capability(const ConversionRequest& request) const override {
    return CONVERSION | PREDICTION | SUGGESTION;
  }

  bool Rewrite(const ConversionRequest& request,
               Segments* segments) const override;

  // Remembers the committed text as context for apps that do not provide
  // the surrounding text.
  void Finish(const ConversionRequest& request,
              const Segments& segments) override;
  void Clear() override;

  // Exposed for tests.
  static std::string BuildPrompt(absl::string_view context,
                                 absl::string_view katakana);
  static std::optional<std::string> ExtractContent(absl::string_view json);
  static std::optional<std::string> ExtractStringField(absl::string_view json,
                                                       absl::string_view key);
  // Alternatives for the first token in a response with n_probs.
  static std::vector<std::string> ExtractTopTokens(absl::string_view json);
  // Moves candidates matching `target` to the top of each conversion segment.
  // Returns true if at least one segment was changed.
  static bool ApplyTarget(absl::string_view target, Segments* segments);
  // Puts `target` at the top of a prediction/suggestion segment whose
  // reading is `reading`. Returns true if the segment was changed.
  static bool ApplyPredictionTarget(absl::string_view target,
                                    absl::string_view reading,
                                    Segment* segment);

 private:
  // Adds "converted + continuation by the language model" as a candidate.
  bool AddContinuation(absl::string_view context, absl::string_view converted,
                       absl::string_view reading, Segment* segment) const;
  // Adds next phrases right after a commit (zero query suggestion).
  bool AddNextPhrases(absl::string_view context, Segment* segment) const;
  // For short readings, moves the suggestions that the language model expects
  // next (given the context) to the top.
  bool RerankByContext(absl::string_view context, absl::string_view reading,
                       Segment* segment) const;
  // When the reading is not a word but a one-key typing mistake of it is
  // (e.g. "arigatoi" -> "arigatou"), adds the corrected word as the second
  // suggestion.
  bool AddTypoCorrection(const ConversionRequest& request,
                         const Segments& segments, absl::string_view reading,
                         Segment* segment) const;
  // Romaji left in the reading (e.g. "ぶらんちをつkる"): tries one-key
  // corrections and puts the most natural one at the top.
  bool FixLeftoverRomaji(const ConversionRequest& request,
                         const Segments& segments, absl::string_view reading,
                         Segment* segment) const;
  // The corrected reading and its conversion for the composition's romaji,
  // or nullopt.
  std::optional<std::pair<std::string, std::string>> BestLeftoverFix(
      const ConversionRequest& request, const Segments& segments) const;
  // Space conversion of a reading with romaji left in it: one segment with
  // the corrected sentence first.
  bool FixLeftoverRomajiInConversion(const ConversionRequest& request,
                                     absl::string_view reading,
                                     Segments* segments) const;
  bool RewriteConversion(const ConversionRequest& request,
                         Segments* segments) const;
  bool RewritePrediction(const ConversionRequest& request,
                         Segments* segments) const;
  std::optional<std::string> Query(const ConversionRequest& request,
                                   const Segments& segments,
                                   absl::string_view reading) const;
  std::string BuildContext(const ConversionRequest& request,
                           const Segments& segments) const;
  // Drops the remembered context when the user moved to another input field.
  void DropContextIfFocusMoved() const ABSL_EXCLUSIVE_LOCKS_REQUIRED(mutex_);

  const dictionary::DictionaryInterface* dictionary_ = nullptr;
  mutable absl::Mutex mutex_;
  mutable std::string committed_ ABSL_GUARDED_BY(mutex_);
  absl::Time last_commit_ ABSL_GUARDED_BY(mutex_) = absl::InfinitePast();
  mutable std::string last_commit_text_ ABSL_GUARDED_BY(mutex_);
  mutable std::string last_surround_ ABSL_GUARDED_BY(mutex_);
  mutable absl::Time last_surround_time_ ABSL_GUARDED_BY(mutex_) =
      absl::InfinitePast();
  mutable uint64_t focus_generation_ ABSL_GUARDED_BY(mutex_) = 0;
  // The last fix of leftover romaji: typed keys and the corrected keys. Keys
  // typed after them reuse the fix.
  mutable std::string typo_raw_ ABSL_GUARDED_BY(mutex_);
  mutable std::string typo_fixed_raw_ ABSL_GUARDED_BY(mutex_);
};

}  // namespace mozc

#endif  // MOZC_REWRITER_AI_REWRITER_H_
