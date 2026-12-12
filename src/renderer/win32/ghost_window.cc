// Copyright 2026 Kombu Project.
// Use of this source code is governed by a BSD-style license.

#include "renderer/win32/ghost_window.h"

#include <atlbase.h>
#include <atltypes.h>
#include <atlwin.h>
#include <wil/resource.h>
#include <windows.h>

#include <algorithm>
#include <cstdint>
#include <string>

#include "base/const.h"
#include "base/win32/wide_char.h"
#include "protocol/candidate_window.pb.h"
#include "protocol/commands.pb.h"
#include "protocol/renderer_command.pb.h"

namespace mozc {
namespace renderer {
namespace win32 {

namespace {

using ATL::CWindow;
using ATL::CWindowImpl;
using ATL::CWinTraits;

constexpr wchar_t kGhostWindowClassName[] = L"KombuGhostWindow";

typedef CWinTraits<WS_POPUP | WS_DISABLED, WS_EX_LAYERED | WS_EX_TOOLWINDOW |
                                               WS_EX_TOPMOST | WS_EX_NOACTIVATE |
                                               WS_EX_TRANSPARENT>
    GhostWindowTraits;

// HKCU\Software\Kombu Project\Kombu\InlinePrediction: 0 = off, else on.
DWORD GetInlinePredictionMode() {
  DWORD value = 1;
  DWORD size = sizeof(value);
  if (::RegGetValueW(HKEY_CURRENT_USER, kMozcRegKey, L"InlinePrediction",
                     RRF_RT_REG_DWORD, nullptr, &value,
                     &size) != ERROR_SUCCESS) {
    return 1;
  }
  return value;
}

std::string PreeditText(const commands::Output& output) {
  std::string text;
  for (const auto& segment : output.preedit().segment()) {
    text += segment.value();
  }
  return text;
}

}  // namespace

class GhostWindow::WindowImpl
    : public CWindowImpl<GhostWindow::WindowImpl, CWindow, GhostWindowTraits> {
 public:
  DECLARE_WND_CLASS_EX(kGhostWindowClassName, 0, COLOR_WINDOW);
  BEGIN_MSG_MAP(WindowImpl)
  END_MSG_MAP()

  void OnUpdate(const commands::RendererCommand& command,
                const LayoutManager& layout_manager) {
    const std::string text = PickText(command);
    if (text.empty()) {
      Hide();
      return;
    }
    const auto& app_info = command.application_info();
    const auto& end = app_info.kombu_composition_end();
    const RECT logical = {end.left(), end.top(), end.right(), end.bottom()};
    RECT physical = {};
    layout_manager.GetRectInPhysicalCoords(
        reinterpret_cast<HWND>(
            static_cast<uintptr_t>(app_info.target_window_handle())),
        logical, &physical);
    const int line_height = physical.bottom - physical.top;
    if (line_height <= 0) {
      Hide();
      return;
    }
    Draw(text, physical.right + std::max(1, line_height / 8), physical.top,
         line_height);
  }

  void Hide() {
    if (IsWindow() && IsWindowVisible()) {
      ShowWindow(SW_HIDE);
    }
  }

 private:
  static std::string PickText(const commands::RendererCommand& command) {
    if (!command.visible() || !command.has_output() ||
        !command.has_application_info() ||
        !command.application_info().has_kombu_composition_end()) {
      return "";
    }
    const commands::Output& output = command.output();
    if (!output.has_preedit() || !output.has_candidate_window()) {
      return "";
    }
    const auto& window = output.candidate_window();
    // Only while typing: once a suggestion is chosen with Tab, it is in the
    // text already.
    if (window.category() != commands::SUGGESTION ||
        window.candidate_size() == 0) {
      return "";
    }
    const DWORD mode = GetInlinePredictionMode();
    if (mode == 0) {
      return "";
    }
    const auto& top = window.candidate(0);
    const std::string preedit = PreeditText(output);
    // Nothing to show if the prediction is just the typed text.
    if (top.value().empty() || top.value() == preedit) {
      return "";
    }
    return top.value();
  }

  void Draw(const std::string& utf8, int left, int top, int line_height) {
    const std::wstring text = mozc::win32::Utf8ToWide(utf8);
    wil::unique_hdc dc(::CreateCompatibleDC(nullptr));
    const int font_height = std::max(8, line_height * 4 / 5);
    wil::unique_hfont font(::CreateFontW(
        -font_height, 0, 0, 0, FW_NORMAL, FALSE, FALSE, FALSE,
        DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
        ANTIALIASED_QUALITY, DEFAULT_PITCH, L"Yu Gothic UI"));
    SIZE extent = {};
    {
      wil::unique_select_object old_font = wil::SelectObject(dc.get(), font.get());
      ::GetTextExtentPoint32W(dc.get(), text.c_str(),
                              static_cast<int>(text.size()), &extent);
    }
    const int width = extent.cx + 2;
    const int height = line_height;
    if (width <= 2) {
      Hide();
      return;
    }
    BITMAPINFO bmi = {};
    bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bmi.bmiHeader.biWidth = width;
    bmi.bmiHeader.biHeight = -height;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    void* bits = nullptr;
    wil::unique_hbitmap bitmap(::CreateDIBSection(
        nullptr, &bmi, DIB_RGB_COLORS, &bits, nullptr, 0));
    if (!bitmap || bits == nullptr) {
      return;
    }
    {
      wil::unique_select_object old_bitmap =
          wil::SelectObject(dc.get(), bitmap.get());
      wil::unique_select_object old_font = wil::SelectObject(dc.get(), font.get());
      ::SetBkMode(dc.get(), TRANSPARENT);
      ::SetTextColor(dc.get(), RGB(255, 255, 255));
      RECT rc = {0, 0, width, height};
      ::DrawTextW(dc.get(), text.c_str(), static_cast<int>(text.size()), &rc,
                  DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX);
    }
    ::GdiFlush();
    // White text on black becomes gray text on a clear background.
    constexpr int kGray = 140;
    uint8_t* p = static_cast<uint8_t*>(bits);
    for (int i = 0; i < width * height; ++i, p += 4) {
      const int a = std::max({p[0], p[1], p[2]});
      const uint8_t c = static_cast<uint8_t>(kGray * a / 255);
      p[0] = p[1] = p[2] = c;
      p[3] = static_cast<uint8_t>(a);
    }
    POINT pos = {left, top};
    SIZE size = {width, height};
    POINT src = {0, 0};
    BLENDFUNCTION func = {AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
    {
      wil::unique_select_object old_bitmap =
          wil::SelectObject(dc.get(), bitmap.get());
      ::UpdateLayeredWindow(m_hWnd, nullptr, &pos, &size, dc.get(), &src, 0,
                            &func, ULW_ALPHA);
    }
    ShowWindow(SW_SHOWNA);
  }
};

GhostWindow::GhostWindow() : impl_(new WindowImpl) {}

GhostWindow::~GhostWindow() {
  if (impl_->IsWindow()) {
    impl_->DestroyWindow();
  }
}

void GhostWindow::Initialize() {
  impl_->Create(nullptr);
  impl_->ShowWindow(SW_HIDE);
}

void GhostWindow::Destroy() {
  if (impl_->IsWindow()) {
    impl_->DestroyWindow();
  }
}

void GhostWindow::OnUpdate(const commands::RendererCommand& command,
                           const LayoutManager& layout_manager) {
  impl_->OnUpdate(command, layout_manager);
}

void GhostWindow::Hide() { impl_->Hide(); }

}  // namespace win32
}  // namespace renderer
}  // namespace mozc
