// Copyright 2026 Kombu Project.
// Use of this source code is governed by a BSD-style license.

// Kombu: the inline prediction, drawn in gray right after the composition.

#ifndef MOZC_RENDERER_WIN32_GHOST_WINDOW_H_
#define MOZC_RENDERER_WIN32_GHOST_WINDOW_H_

#include <memory>

#include "protocol/renderer_command.pb.h"
#include "renderer/win32/win32_renderer_util.h"

namespace mozc {
namespace renderer {
namespace win32 {

class GhostWindow {
 public:
  GhostWindow();
  GhostWindow(const GhostWindow&) = delete;
  GhostWindow& operator=(const GhostWindow&) = delete;
  ~GhostWindow();

  void Initialize();
  void Destroy();
  void OnUpdate(const commands::RendererCommand& command,
                const LayoutManager& layout_manager);
  void Hide();

 private:
  class WindowImpl;
  std::unique_ptr<WindowImpl> impl_;
};

}  // namespace win32
}  // namespace renderer
}  // namespace mozc

#endif  // MOZC_RENDERER_WIN32_GHOST_WINDOW_H_
