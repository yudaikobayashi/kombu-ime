// Copyright 2026 Yudai Kobayashi
// SPDX-License-Identifier: MIT

#include "rewriter/ai_rewriter.h"

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <fstream>
#include <string>
#include <utility>
#include <vector>

#include "absl/log/log.h"
#include "absl/strings/match.h"
#include "absl/strings/str_cat.h"
#include "absl/strings/string_view.h"
#include "absl/synchronization/mutex.h"
#include "absl/time/time.h"
#include "base/clock.h"
#include "base/strings/japanese.h"
#include "base/system_util.h"
#include "base/util.h"
#include "converter/attribute.h"
#include "converter/segments.h"
#include "request/conversion_request.h"
#include "request/kombu_focus.h"

#ifdef _WIN32
#include <windows.h>
#include <winhttp.h>
#pragma comment(lib, "winhttp.lib")
#endif  // _WIN32

namespace mozc {
namespace {

// zenz special tokens (U+EE00, U+EE01, U+EE02).
constexpr absl::string_view kInputTag = "\xEE\xB8\x80";
constexpr absl::string_view kOutputTag = "\xEE\xB8\x81";
constexpr absl::string_view kContextTag = "\xEE\xB8\x82";

constexpr size_t kMaxContextChars = 40;
constexpr size_t kMaxReadingChars = 60;
constexpr int kMaxCandidatesToSearch = 50;
// Committed text older than this is not used as context.
constexpr absl::Duration kCommitContextTtl = absl::Seconds(60);
// How long the last surrounding text given by the app is reused when the app
// sends an empty one (typically at the moment of conversion).
constexpr absl::Duration kSurroundReuseTtl = absl::Seconds(5);

constexpr wchar_t kHost[] = L"127.0.0.1";
constexpr int kPort = 8765;
constexpr int kConnectTimeoutMs = 50;
constexpr int kReceiveTimeoutMs = 400;
// Language model (sarashina) used for continuation.
constexpr int kLmPort = 8766;
constexpr int kLmReceiveTimeoutMs = 300;
constexpr int kLmMaxTokens = 8;
constexpr size_t kMinReadingCharsForContinuation = 2;
// Right after a commit: how many first tokens to branch from, and how many
// phrases to show at most.
constexpr int kNextPhraseBranches = 8;
constexpr int kMaxNextPhrases = 3;
constexpr size_t kMinNextPhraseContextChars = 2;
// Reranking of suggestions for short readings (1 to 4 kana): how many first
// tokens to ask for, and how many candidates to move up at most.
constexpr size_t kRerankMaxReadingChars = 4;
constexpr int kRerankTopTokens = 40;
constexpr int kRerankMaxPromote = 3;

void AppendJsonString(absl::string_view s, std::string* out) {
  out->push_back('"');
  for (const char c : s) {
    switch (c) {
      case '"':
        out->append("\\\"");
        break;
      case '\\':
        out->append("\\\\");
        break;
      case '\n':
        out->append("\\n");
        break;
      case '\r':
        out->append("\\r");
        break;
      case '\t':
        out->append("\\t");
        break;
      default:
        if (static_cast<unsigned char>(c) < 0x20) {
          constexpr char kHex[] = "0123456789abcdef";
          out->append("\\u00");
          out->push_back(kHex[(c >> 4) & 0xf]);
          out->push_back(kHex[c & 0xf]);
        } else {
          out->push_back(c);
        }
    }
  }
  out->push_back('"');
}

void AppendUtf8(uint32_t cp, std::string* out) {
  if (cp < 0x80) {
    out->push_back(static_cast<char>(cp));
  } else if (cp < 0x800) {
    out->push_back(static_cast<char>(0xC0 | (cp >> 6)));
    out->push_back(static_cast<char>(0x80 | (cp & 0x3F)));
  } else if (cp < 0x10000) {
    out->push_back(static_cast<char>(0xE0 | (cp >> 12)));
    out->push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
    out->push_back(static_cast<char>(0x80 | (cp & 0x3F)));
  } else {
    out->push_back(static_cast<char>(0xF0 | (cp >> 18)));
    out->push_back(static_cast<char>(0x80 | ((cp >> 12) & 0x3F)));
    out->push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
    out->push_back(static_cast<char>(0x80 | (cp & 0x3F)));
  }
}

int HexValue(char c) {
  if (c >= '0' && c <= '9') return c - '0';
  if (c >= 'a' && c <= 'f') return c - 'a' + 10;
  if (c >= 'A' && c <= 'F') return c - 'A' + 10;
  return -1;
}

std::optional<uint32_t> ParseHex4(absl::string_view s) {
  if (s.size() < 4) return std::nullopt;
  uint32_t v = 0;
  for (int i = 0; i < 4; ++i) {
    const int h = HexValue(s[i]);
    if (h < 0) return std::nullopt;
    v = (v << 4) | h;
  }
  return v;
}

// Appends one line to <profile>/ai_debug.log, only when the file
// <profile>/ai_debug.enabled exists when the server starts.
bool DebugLogEnabled() {
  static const bool enabled = [] {
    std::ifstream flag(SystemUtil::GetUserProfileDirectory() +
                       "/ai_debug.enabled");
    return flag.good();
  }();
  return enabled;
}

void DebugLog(absl::string_view line) {
  if (!DebugLogEnabled()) return;
  static absl::Mutex* mu = new absl::Mutex();
  absl::MutexLock lock(mu);
  std::ofstream out(SystemUtil::GetUserProfileDirectory() + "/ai_debug.log",
                    std::ios::app | std::ios::binary);
  out << absl::FormatTime("%H:%M:%E3S", Clock::GetAbslTime(),
                          absl::LocalTimeZone())
      << " " << line << '\n';
}

std::string TopValues(const Segments& segments) {
  std::string out;
  for (const Segment& segment : segments.conversion_segments()) {
    if (!out.empty()) out.append("|");
    if (segment.candidates_size() > 0) out.append(segment.candidate(0).value);
  }
  return out;
}

#ifdef _WIN32
std::optional<std::string> HttpPost(int port, const wchar_t* path,
                                    const std::string& body,
                                    int receive_timeout_ms) {
  std::optional<std::string> result;
  HINTERNET session =
      WinHttpOpen(L"mozc-ai", WINHTTP_ACCESS_TYPE_NO_PROXY,
                  WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0);
  if (session == nullptr) return std::nullopt;
  WinHttpSetTimeouts(session, kConnectTimeoutMs, kConnectTimeoutMs,
                     receive_timeout_ms, receive_timeout_ms);
  HINTERNET connect = WinHttpConnect(session, kHost, port, 0);
  HINTERNET request = nullptr;
  if (connect != nullptr) {
    request = WinHttpOpenRequest(connect, L"POST", path, nullptr,
                                 WINHTTP_NO_REFERER,
                                 WINHTTP_DEFAULT_ACCEPT_TYPES, 0);
  }
  if (request != nullptr &&
      WinHttpSendRequest(request, L"Content-Type: application/json\r\n",
                         static_cast<DWORD>(-1L),
                         const_cast<char*>(body.data()),
                         static_cast<DWORD>(body.size()),
                         static_cast<DWORD>(body.size()), 0) &&
      WinHttpReceiveResponse(request, nullptr)) {
    std::string response;
    DWORD available = 0;
    while (WinHttpQueryDataAvailable(request, &available) && available > 0) {
      const size_t offset = response.size();
      response.resize(offset + available);
      DWORD read = 0;
      if (!WinHttpReadData(request, response.data() + offset, available,
                           &read)) {
        break;
      }
      response.resize(offset + read);
    }
    result = std::move(response);
  }
  if (request != nullptr) WinHttpCloseHandle(request);
  if (connect != nullptr) WinHttpCloseHandle(connect);
  WinHttpCloseHandle(session);
  return result;
}
#else
std::optional<std::string> HttpPost(int port, const wchar_t* path,
                                    const std::string& body,
                                    int receive_timeout_ms) {
  return std::nullopt;
}
#endif  // _WIN32

}  // namespace

std::string AiRewriter::BuildPrompt(absl::string_view context,
                                    absl::string_view katakana) {
  std::string prompt;
  if (!context.empty()) {
    absl::StrAppend(&prompt, kContextTag, context);
  }
  absl::StrAppend(&prompt, kInputTag, katakana, kOutputTag);
  return prompt;
}

std::optional<std::string> AiRewriter::ExtractContent(absl::string_view json) {
  return ExtractStringField(json, "\"content\":");
}

std::vector<std::string> AiRewriter::ExtractTopTokens(absl::string_view json) {
  std::vector<std::string> tokens;
  constexpr absl::string_view kTop = "\"top_logprobs\":";
  constexpr absl::string_view kToken = "\"token\":";
  size_t pos = json.find(kTop);
  if (pos == absl::string_view::npos) return tokens;
  // Used with n_predict = 1, so every "token" after "top_logprobs" is one of
  // the alternatives for the first token.
  while ((pos = json.find(kToken, pos)) != absl::string_view::npos) {
    std::optional<std::string> token =
        ExtractStringField(json.substr(pos), kToken);
    if (token) tokens.push_back(*std::move(token));
    pos += kToken.size();
  }
  return tokens;
}

std::optional<std::string> AiRewriter::ExtractStringField(
    absl::string_view json, absl::string_view key) {
  const absl::string_view kKey = key;
  size_t pos = json.find(kKey);
  if (pos == absl::string_view::npos) return std::nullopt;
  pos += kKey.size();
  while (pos < json.size() && json[pos] == ' ') ++pos;
  if (pos >= json.size() || json[pos] != '"') return std::nullopt;
  ++pos;
  std::string out;
  while (pos < json.size()) {
    const char c = json[pos];
    if (c == '"') return out;
    if (c != '\\') {
      out.push_back(c);
      ++pos;
      continue;
    }
    if (pos + 1 >= json.size()) return std::nullopt;
    const char e = json[pos + 1];
    pos += 2;
    switch (e) {
      case 'n':
        out.push_back('\n');
        break;
      case 't':
        out.push_back('\t');
        break;
      case 'r':
        out.push_back('\r');
        break;
      case 'b':
        out.push_back('\b');
        break;
      case 'f':
        out.push_back('\f');
        break;
      case 'u': {
        std::optional<uint32_t> cp = ParseHex4(json.substr(pos));
        if (!cp) return std::nullopt;
        pos += 4;
        if (*cp >= 0xD800 && *cp < 0xDC00 && pos + 6 <= json.size() &&
            json[pos] == '\\' && json[pos + 1] == 'u') {
          std::optional<uint32_t> lo = ParseHex4(json.substr(pos + 2));
          if (lo && *lo >= 0xDC00 && *lo < 0xE000) {
            *cp = 0x10000 + ((*cp - 0xD800) << 10) + (*lo - 0xDC00);
            pos += 6;
          }
        }
        AppendUtf8(*cp, &out);
        break;
      }
      default:  // '"', '\\', '/'
        out.push_back(e);
    }
  }
  return std::nullopt;
}

bool AiRewriter::ApplyTarget(absl::string_view target, Segments* segments) {
  bool modified = false;
  size_t pos = 0;
  for (Segment& segment : segments->conversion_segments()) {
    const absl::string_view rest = target.substr(pos);
    const int limit = std::min<int>(static_cast<int>(segment.candidates_size()),
                                    kMaxCandidatesToSearch);
    int best = -1;
    size_t best_len = 0;
    for (int i = 0; i < limit; ++i) {
      const absl::string_view value = segment.candidate(i).value;
      if (value.empty() || !absl::StartsWith(rest, value)) continue;
      if (value.size() > best_len) {
        best = i;
        best_len = value.size();
      }
    }
    if (best < 0) break;  // The model output no longer matches; stop here.
    if (best > 0) {
      segment.move_candidate(best, 0);
      modified = true;
    }
    pos += best_len;
  }
  return modified;
}

std::string TrimToLastChars(std::string text, size_t max_chars) {
  const size_t len = Util::CharsLen(text);
  if (len <= max_chars) return text;
  return std::string(Util::Utf8SubString(text, len - max_chars, max_chars));
}

void AiRewriter::Finish(const ConversionRequest& request,
                        const Segments& segments) {
  std::string text;
  for (const Segment& segment : segments.conversion_segments()) {
    if (segment.candidates_size() > 0) {
      text.append(segment.candidate(0).value);
    }
  }
  DebugLog(absl::StrCat("finish type=", static_cast<int>(request.request_type()),
                        " text=[", text, "]"));
  if (text.empty()) return;
  const absl::Time now = Clock::GetAbslTime();
  absl::MutexLock lock(&mutex_);
  DropContextIfFocusMoved();
  if (now - last_commit_ > kCommitContextTtl) committed_.clear();
  committed_ = TrimToLastChars(committed_ + text, kMaxContextChars);
  last_commit_ = now;
  last_commit_text_ = text;
}

void AiRewriter::DropContextIfFocusMoved() const {
  const uint64_t generation = kombu::FocusGeneration().load();
  if (generation == focus_generation_) return;
  focus_generation_ = generation;
  committed_.clear();
  last_commit_text_.clear();
  last_surround_.clear();
  last_surround_time_ = absl::InfinitePast();
}

void AiRewriter::Clear() {
  absl::MutexLock lock(&mutex_);
  committed_.clear();
}

std::string AiRewriter::BuildContext(const ConversionRequest& request,
                                     const Segments& segments) const {
  if (!request.config().kombu_use_context()) return std::string();
  std::string context = request.GetSurroundingContext().first;
  // Some apps include the text being composed (e.g. "推論がきいt") in the
  // surrounding text. Cut it off at the last occurrence of the reading.
  if (!context.empty() && segments.conversion_segments_size() > 0) {
    std::string reading;
    for (const Segment& segment : segments.conversion_segments()) {
      reading.append(segment.key());
    }
    if (!reading.empty()) {
      for (size_t n = Util::CharsLen(reading); n > 0; --n) {
        const absl::string_view prefix = Util::Utf8SubString(reading, 0, n);
        const size_t pos = context.rfind(prefix);
        if (pos != std::string::npos && context.size() - pos - prefix.size() <= 3) {
          context.resize(pos);
          break;
        }
      }
    }
  }
  {
    const absl::Time now = Clock::GetAbslTime();
    absl::MutexLock lock(&mutex_);
    DropContextIfFocusMoved();
    if (!request.GetSurroundingContext().first.empty()) {
      // The app provides the surrounding text. Remember it, since some apps
      // send an empty one at the moment of conversion.
      last_surround_ = context;
      last_surround_time_ = now;
    } else if (now - last_surround_time_ <= kSurroundReuseTtl) {
      context = last_surround_;
      // Right after a commit, the app has not reported the committed text yet.
      if (last_commit_ >= last_surround_time_) {
        context.append(last_commit_text_);
      }
    } else if (now - last_commit_ <= kCommitContextTtl) {
      // The app does not provide the surrounding text at all.
      context = committed_;
    }
  }
  const size_t len = Util::CharsLen(context);
  if (len > kMaxContextChars) {
    context = std::string(
        Util::Utf8SubString(context, len - kMaxContextChars, kMaxContextChars));
  }
  return context;
}

std::optional<std::string> AiRewriter::Query(const ConversionRequest& request,
                                             const Segments& segments,
                                             absl::string_view reading) const {
  if (reading.empty() || Util::CharsLen(reading) > kMaxReadingChars) {
    return std::nullopt;
  }
  const std::string context = BuildContext(request, segments);
  const std::string prompt =
      BuildPrompt(context, japanese::HiraganaToKatakana(reading));
  std::string body = "{\"prompt\":";
  AppendJsonString(prompt, &body);
  body.append(
      ",\"n_predict\":64,\"temperature\":0,\"cache_prompt\":true,\"stop\":[");
  AppendJsonString(kInputTag, &body);
  body.push_back(',');
  AppendJsonString(kOutputTag, &body);
  body.push_back(',');
  AppendJsonString(kContextTag, &body);
  body.append(",\"</s>\"]}");

  const std::optional<std::string> response = HttpPost(kPort, L"/completion", body, kReceiveTimeoutMs);
  std::optional<std::string> content;
  if (response) content = ExtractContent(*response);
  DebugLog(absl::StrCat("query type=", static_cast<int>(request.request_type()),
                        " surround=[", request.GetSurroundingContext().first,
                        "] ctx=[", context, "] reading=[", reading,
                        "] target=[", content ? *content : "(none)", "]"));
  if (!content || content->empty()) return std::nullopt;
  return content;
}

bool AiRewriter::ApplyPredictionTarget(absl::string_view target,
                                       absl::string_view reading,
                                       Segment* segment) {
  const int size = std::min<int>(static_cast<int>(segment->candidates_size()),
                                 kMaxCandidatesToSearch);
  if (size == 0) return false;
  if (target == reading) {
    // The model keeps the reading as is (e.g. "には"). Act only when Mozc's
    // top candidate converted the leading kana (e.g. "二は").
    const absl::string_view first_char = Util::Utf8SubString(reading, 0, 1);
    if (absl::StartsWith(segment->candidate(0).value, first_char)) {
      return false;
    }
  }
  // The model output may be a partial conversion of an unfinished word
  // (e.g. "に穴があ"), so take the first candidate that starts with it.
  for (int i = 0; i < size; ++i) {
    if (absl::StartsWith(segment->candidate(i).value, target)) {
      if (i == 0) return false;
      segment->move_candidate(i, 0);
      return true;
    }
  }
  return false;
}

namespace {

// Cleans a continuation written by the language model. Returns false if it
// should not be shown.
bool CleanContinuation(std::string* cont) {
  // Keep up to the first "。", "、", "！" or "？".
  for (absl::string_view end : {"\xE3\x80\x82", "\xE3\x80\x81",
                                "\xEF\xBC\x81", "\xEF\xBC\x9F"}) {
    const size_t pos = cont->find(end);
    if (pos != std::string::npos) cont->resize(pos + end.size());
  }
  // Drop an incomplete UTF-8 tail cut by the token limit.
  while (!cont->empty() &&
         (static_cast<unsigned char>(cont->back()) & 0xC0) == 0x80) {
    size_t start = cont->size() - 1;
    while (start > 0 &&
           (static_cast<unsigned char>((*cont)[start]) & 0xC0) == 0x80) {
      --start;
    }
    const unsigned char lead = static_cast<unsigned char>((*cont)[start]);
    const size_t need = lead >= 0xF0   ? 4
                        : lead >= 0xE0 ? 3
                        : lead >= 0xC0 ? 2
                                       : 1;
    if (cont->size() - start >= need) break;
    cont->resize(start);
  }
  // Drop continuations with ASCII, full-width digits, brackets or ellipses;
  // they are mostly noise from the small model.
  bool noisy = false;
  for (const char c : *cont) {
    if (static_cast<unsigned char>(c) < 0x80) noisy = true;
  }
  for (absl::string_view bad :
       {"\xEF\xBC\x90", "\xEF\xBC\x91", "\xEF\xBC\x92", "\xEF\xBC\x93",
        "\xEF\xBC\x94", "\xEF\xBC\x95", "\xEF\xBC\x96", "\xEF\xBC\x97",
        "\xEF\xBC\x98", "\xEF\xBC\x99", "\xE3\x80\x8C", "\xE3\x80\x8D",
        "\xEF\xBC\x88", "\xEF\xBC\x89", "\xE2\x80\xA6"}) {
    if (absl::StrContains(*cont, bad)) noisy = true;
  }
  if (noisy || Util::CharsLen(*cont) < 2 ||
      absl::StartsWith(*cont, "\xE3\x80\x81") ||
      absl::StartsWith(*cont, "\xE3\x80\x82")) {
    DebugLog(absl::StrCat("  cont skip=[", *cont, "]"));
    return false;
  }
  return true;
}

// Inserts a candidate made by the language model at `index`, unless the same
// value is already there.
bool InsertLmCandidate(absl::string_view key, absl::string_view value,
                       int index, Segment* segment) {
  for (size_t i = 0; i < segment->candidates_size(); ++i) {
    if (segment->candidate(i).value == value) return false;
  }
  converter::Candidate candidate = segment->candidates_size() > 0
                                       ? segment->candidate(0)
                                       : converter::Candidate();
  candidate.key = std::string(key);
  candidate.content_key = std::string(key);
  candidate.value = std::string(value);
  candidate.content_value = std::string(value);
  candidate.inner_segment_boundary.clear();
  // The renderer shows this marker as a small dot.
  candidate.description = "KombuAI";
  candidate.display_value.clear();
  candidate.prefix.clear();
  candidate.suffix.clear();
  candidate.consumed_key_size = 0;
  candidate.attributes |= converter::Attribute::NO_LEARNING;
  index = std::min<int>(index, static_cast<int>(segment->candidates_size()));
  *segment->insert_candidate(index) = std::move(candidate);
  DebugLog(absl::StrCat("  cont add=[", value, "]"));
  return true;
}

std::optional<std::string> LmComplete(absl::string_view prompt, int n_predict,
                                      bool stop_at_punctuation) {
  std::string body = "{\"prompt\":";
  AppendJsonString(prompt, &body);
  absl::StrAppend(&body, ",\"n_predict\":", n_predict,
                  ",\"temperature\":0,\"cache_prompt\":true,\"stop\":[\"\\n\"",
                  stop_at_punctuation
                      ? ",\"\xE3\x80\x82\",\"\xE3\x80\x81\"]}"
                      : "]}");
  const std::optional<std::string> response =
      HttpPost(kLmPort, L"/completion", body, kLmReceiveTimeoutMs);
  if (!response) {
    DebugLog("  cont no response");
    return std::nullopt;
  }
  return AiRewriter::ExtractContent(*response);
}

}  // namespace

bool AiRewriter::AddContinuation(absl::string_view context,
                                 absl::string_view converted,
                                 absl::string_view reading,
                                 Segment* segment) const {
  if (segment->candidates_size() == 0) return false;
  // Continue only from a complete word: Mozc must have a candidate that
  // converts exactly the typed reading into `converted`.
  bool complete = false;
  for (size_t i = 0; i < segment->candidates_size(); ++i) {
    const converter::Candidate& c = segment->candidate(i);
    if (c.key == reading && c.value == converted) {
      complete = true;
      break;
    }
  }
  if (!complete) return false;
  std::optional<std::string> cont =
      LmComplete(absl::StrCat(context, converted), kLmMaxTokens, false);
  if (!cont || !CleanContinuation(&*cont)) return false;
  return InsertLmCandidate(reading, absl::StrCat(converted, *cont), 1,
                           segment);
}

bool AiRewriter::AddNextPhrases(absl::string_view context,
                                Segment* segment) const {
  // With a very short context (e.g. only "よろしく") the guesses are poor.
  if (Util::CharsLen(context) < kMinNextPhraseContextChars) return false;
  // Ask for the most likely first tokens, then let each one continue, so that
  // several different phrases are offered like smartphone keyboards.
  std::string body = "{\"prompt\":";
  AppendJsonString(context, &body);
  absl::StrAppend(&body, ",\"n_predict\":1,\"temperature\":0,",
                  "\"cache_prompt\":true,\"n_probs\":", kNextPhraseBranches,
                  "}");
  const std::optional<std::string> response =
      HttpPost(kLmPort, L"/completion", body, kLmReceiveTimeoutMs);
  if (!response) {
    DebugLog("  next no response");
    return false;
  }
  // Mozc's own suggestions (learned from the user's history) come first.
  bool added = false;
  int count = 0;
  for (const std::string& token : ExtractTopTokens(*response)) {
    if (count >= kMaxNextPhrases) break;
    // Skip punctuation, spaces and ASCII-only tokens.
    if (token.empty() || static_cast<unsigned char>(token[0]) < 0x80 ||
        absl::StartsWith(token, "\xE3\x80\x81") ||
        absl::StartsWith(token, "\xE3\x80\x82") ||
        absl::StartsWith(token, "\xE3\x80\x8C")) {
      continue;
    }
    std::optional<std::string> rest =
        LmComplete(absl::StrCat(context, token), kLmMaxTokens, true);
    if (!rest) continue;
    std::string phrase = absl::StrCat(token, *rest);
    if (!CleanContinuation(&phrase)) continue;
    if (InsertLmCandidate(phrase, phrase,
                          static_cast<int>(segment->candidates_size()),
                          segment)) {
      ++count;
      added = true;
    }
  }
  return added;
}

bool AiRewriter::RerankByContext(absl::string_view context,
                                 Segment* segment) const {
  if (context.empty() || segment->candidates_size() < 2) return false;
  std::string body = "{\"prompt\":";
  AppendJsonString(context, &body);
  absl::StrAppend(&body, ",\"n_predict\":1,\"temperature\":0,",
                  "\"cache_prompt\":true,\"n_probs\":", kRerankTopTokens, "}");
  const std::optional<std::string> response =
      HttpPost(kLmPort, L"/completion", body, kLmReceiveTimeoutMs);
  if (!response) {
    DebugLog("  rerank no response");
    return false;
  }
  const std::vector<std::string> tokens = ExtractTopTokens(*response);
  // Rank of the most likely token that agrees with each candidate.
  const int size = std::min<int>(static_cast<int>(segment->candidates_size()),
                                 kMaxCandidatesToSearch);
  std::vector<std::pair<int, int>> matched;  // (token rank, candidate index)
  for (int i = 0; i < size; ++i) {
    const std::string& value = segment->candidate(i).value;
    for (int r = 0; r < static_cast<int>(tokens.size()); ++r) {
      const std::string& token = tokens[r];
      if (token.empty() || static_cast<unsigned char>(token[0]) < 0x80) {
        continue;
      }
      if (absl::StartsWith(value, token) || absl::StartsWith(token, value)) {
        matched.emplace_back(r, i);
        break;
      }
    }
  }
  if (matched.empty()) return false;
  std::stable_sort(matched.begin(), matched.end());
  if (matched.size() > kRerankMaxPromote) matched.resize(kRerankMaxPromote);
  // Move them to the top in order. Collect the candidates first, since
  // moving changes the indices.
  std::vector<converter::Candidate> promoted;
  std::vector<int> indices;
  for (const auto& [rank, index] : matched) {
    promoted.push_back(segment->candidate(index));
    indices.push_back(index);
  }
  std::sort(indices.rbegin(), indices.rend());
  for (int index : indices) segment->erase_candidate(index);
  for (int k = 0; k < static_cast<int>(promoted.size()); ++k) {
    *segment->insert_candidate(k) = std::move(promoted[k]);
  }
  DebugLog(absl::StrCat("  rerank top=[", segment->candidate(0).value, "]"));
  return true;
}

bool AiRewriter::RewriteConversion(const ConversionRequest& request,
                                   Segments* segments) const {
  // The predictor runs a nested conversion on every keystroke; the
  // prediction path below already handles that case.
  if (request.options().used_in_predictor_realtime_conversion) return false;
  std::string reading;
  for (const Segment& segment : segments->conversion_segments()) {
    if (segment.segment_type() == Segment::FIXED_VALUE) return false;
    reading.append(segment.key());
  }
  const std::optional<std::string> target = Query(request, *segments, reading);
  if (!target) return false;
  DebugLog(absl::StrCat("  conv before=[", TopValues(*segments), "]"));
  const bool changed = ApplyTarget(*target, segments);
  DebugLog(absl::StrCat("  conv after =[", TopValues(*segments),
                        "] changed=", changed));
  return changed;
}

bool AiRewriter::RewritePrediction(const ConversionRequest& request,
                                   Segments* segments) const {
  if (segments->conversion_segments_size() != 1) return false;
  Segment* segment = segments->mutable_conversion_segment(0);
  const std::string reading(segment->key());
  if (reading.empty()) {
    // Zero query suggestion right after a commit: suggest next phrases.
    const bool added =
        AddNextPhrases(BuildContext(request, *segments), segment);
    DebugLog(absl::StrCat("  zero query candidates=",
                          segment->candidates_size()));
    return added;
  }
  const std::string context = BuildContext(request, *segments);
  const size_t reading_chars = Util::CharsLen(reading);
  const bool short_reading = reading_chars <= kRerankMaxReadingChars;
  bool changed = false;
  if (short_reading) changed |= RerankByContext(context, segment);
  const std::optional<std::string> target = Query(request, *segments, reading);
  if (target) {
    if (!short_reading) {
      changed |= ApplyPredictionTarget(*target, reading, segment);
    }
    if (reading_chars >= kMinReadingCharsForContinuation) {
      changed |= AddContinuation(context, *target, reading, segment);
    }
  }
  // The predictor gives a larger pool for suggestions so that the model can
  // pick from it; cut it back to the configured size (+1 for the
  // continuation).
  if (request.request_type() == ConversionRequest::SUGGESTION &&
      !request.request().mixed_conversion()) {
    const size_t limit =
        std::clamp<int>(request.config().suggestions_size(), 1, 9) + 1;
    if (segment->candidates_size() > limit) {
      segment->erase_candidates(limit, segment->candidates_size() - limit);
      changed = true;
    }
  }
  DebugLog(absl::StrCat("  pred top=[",
                        segment->candidates_size() > 0
                            ? segment->candidate(0).value
                            : std::string(),
                        "] changed=", changed));
  return changed;
}

bool AiRewriter::Rewrite(const ConversionRequest& request,
                         Segments* segments) const {
  if (segments->conversion_segments_size() == 0) return false;
  if (!request.config().kombu_use_language_model()) return false;
  switch (request.request_type()) {
    case ConversionRequest::CONVERSION:
      return RewriteConversion(request, segments);
    case ConversionRequest::PREDICTION:
    case ConversionRequest::SUGGESTION:
      return RewritePrediction(request, segments);
    default:
      return false;
  }
}

}  // namespace mozc
