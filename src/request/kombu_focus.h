// Kombu: counts moves between input fields (sessions), so that text typed in
// one window is not used as context in another.
#ifndef MOZC_REQUEST_KOMBU_FOCUS_H_
#define MOZC_REQUEST_KOMBU_FOCUS_H_

#include <atomic>
#include <cstdint>

namespace mozc::kombu {

inline std::atomic<uint64_t>& FocusGeneration() {
  static std::atomic<uint64_t> generation{0};
  return generation;
}

}  // namespace mozc::kombu

#endif  // MOZC_REQUEST_KOMBU_FOCUS_H_
