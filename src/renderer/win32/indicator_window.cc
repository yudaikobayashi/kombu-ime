// Copyright 2010-2021, Google Inc.
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are
// met:
//
//     * Redistributions of source code must retain the above copyright
// notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above
// copyright notice, this list of conditions and the following disclaimer
// in the documentation and/or other materials provided with the
// distribution.
//     * Neither the name of Google Inc. nor the names of its
// contributors may be used to endorse or promote products derived from
// this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
// OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
// LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
// DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
// THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

#include "renderer/win32/indicator_window.h"

#include <atlbase.h>
#include <atltypes.h>
#include <atlwin.h>
#include <wil/resource.h>
#include <windows.h>

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <iterator>
#include <vector>

#include "absl/log/check.h"
#include "base/const.h"
#include "base/win32/wide_char.h"
#include "protocol/commands.pb.h"
#include "protocol/renderer_command.pb.h"
#include "renderer/win32/win32_font_util.h"
#include "renderer/win32/win32_image_util.h"
#include "renderer/win32/resource.h"
#include "renderer/win32/win32_renderer_util.h"

namespace mozc {
namespace renderer {
namespace win32 {

namespace {

using ATL::CWindow;
using ATL::CWindowImpl;
using ATL::CWinTraits;

using ::mozc::commands::Status;
typedef ::mozc::commands::RendererCommand::ApplicationInfo ApplicationInfo;

// 96 DPI is the default DPI in Windows.
constexpr int kDefaultDPI = 96;

// As Discussed in b/2317702, UI windows are disabled by default because it is
// hard for a user to find out what caused the problem than finding that the
// operations seems to be disabled on the UI window when
// SPI_GETACTIVEWINDOWTRACKING is enabled.
// TODO(yukawa): Support mouse operations before we add a GUI feature which
//     requires UI interaction by mouse and/or touch. (b/2954874)
typedef CWinTraits<WS_POPUP | WS_DISABLED, WS_EX_LAYERED | WS_EX_TOOLWINDOW |
                                               WS_EX_TOPMOST | WS_EX_NOACTIVATE>
    IndicatorWindowTraits;

struct Sprite {
  wil::unique_hbitmap bitmap;
  CPoint offset;
};

// Timer event IDs
const UINT_PTR kTimerEventFadeStart = 0;
const UINT_PTR kTimerEventFading = 1;

constexpr DWORD kStartFadingOutDelay = 2500;  // msec
constexpr DWORD kFadingOutInterval = 16;      // msec
constexpr int kFadingOutAlphaDelta = 32;

// Kombu: reads HKCU\Software\Kombu Project\Kombu\<name> (DWORD).
DWORD GetKombuDword(const wchar_t* name, DWORD default_value) {
  DWORD value = default_value;
  DWORD size = sizeof(value);
  if (::RegGetValueW(HKEY_CURRENT_USER, kMozcRegKey, name, RRF_RT_REG_DWORD,
                     nullptr, &value, &size) != ERROR_SUCCESS) {
    return default_value;
  }
  return value;
}

// Kombu: mark colors chosen in the settings window. 0 = automatic.
bool GetKombuMarkColor(DWORD index, int* r, int* g, int* b) {
  static constexpr int kColors[][3] = {
      {20, 20, 20},    // black
      {128, 128, 128}, // gray
      {0, 103, 192},   // blue
      {16, 124, 16},   // green
      {202, 80, 16},   // orange
  };
  if (index < 1 || index > std::size(kColors)) {
    return false;
  }
  *r = kColors[index - 1][0];
  *g = kColors[index - 1][1];
  *b = kColors[index - 1][2];
  return true;
}

double GetDPIScaling() {
  wil::unique_hdc desktop_dc(::GetDC(nullptr));
  const int dpi_x = ::GetDeviceCaps(desktop_dc.get(), LOGPIXELSX);
  return static_cast<double>(dpi_x) / kDefaultDPI;
}

}  // namespace

class IndicatorWindow::WindowImpl
    : public CWindowImpl<IndicatorWindow::WindowImpl, CWindow,
                         IndicatorWindowTraits> {
 public:
  DECLARE_WND_CLASS_EX(kIndicatorWindowClassName, 0, COLOR_WINDOW);
  WindowImpl() : alpha_(255), dpi_scaling_(GetDPIScaling()) {
    sprites_.resize(commands::NUM_OF_COMPOSITIONS);
  }
  WindowImpl(const WindowImpl&) = delete;
  WindowImpl& operator=(const WindowImpl&) = delete;

  BEGIN_MSG_MAP(WindowImpl)
  MESSAGE_HANDLER(WM_CREATE, OnCreate)
  MESSAGE_HANDLER(WM_TIMER, OnTimer)
  MESSAGE_HANDLER(WM_SETTINGCHANGE, OnSettingChange)
  END_MSG_MAP()

  void OnUpdate(const commands::RendererCommand& command,
                LayoutManager* layout_manager) {
    KillTimer(kTimerEventFading);
    KillTimer(kTimerEventFadeStart);

    bool visible = false;
    IndicatorWindowLayout indicator_layout;
    if (command.has_visible() && command.visible() &&
        command.has_application_info() &&
        command.application_info().has_indicator_info() &&
        command.application_info().indicator_info().has_status()) {
      const ApplicationInfo& app_info = command.application_info();
      visible =
          layout_manager->LayoutIndicatorWindow(app_info, &indicator_layout);
    }
    if (!visible) {
      HideIndicator();
      return;
    }
    DCHECK(command.has_application_info());
    DCHECK(command.application_info().has_indicator_info());
    DCHECK(command.application_info().indicator_info().has_status());
    const Status& status = command.application_info().indicator_info().status();

    const int kombu_style =
        command.application_info().indicator_info().kombu_style();
    if (kombu_style == 1 || kombu_style == 2) {
      // Kombu: a small mark beside the cursor, shown for a moment when the
      // mode changes or another window gets the focus. Hidden while typing.
      const bool on = status.has_activated() && status.activated();
      const uint64_t key =
          (static_cast<uint64_t>(command.application_info()
                                     .target_window_handle())
           << 8) |
          (static_cast<uint64_t>(status.mode() & 0x7f) << 1) | (on ? 1 : 0);
      const bool composing = command.has_output() &&
                             command.output().has_preedit();
      const DWORD now = ::GetTickCount();
      if (composing) {
        HideIndicator();
        show_until_ = now;  // Typing ends the moment.
        last_key_ = key;
        return;
      }
      // 0 = always.
      const DWORD show_time = GetKombuDword(L"ModeIndicatorTime", 2000);
      const DWORD opacity =
          std::clamp<DWORD>(GetKombuDword(L"ModeIndicatorOpacity", 100), 10,
                            100);
      const DWORD color = GetKombuDword(L"ModeIndicatorColor", 0);
      if (color != mark_color_) {
        mark_color_ = color;
        for (auto& mark : marks_) {
          mark.reset();
        }
      }
      if (!has_last_key_ || key != last_key_) {
        has_last_key_ = true;
        last_key_ = key;
        show_until_ = now + show_time;
      }
      const LONG remaining =
          show_time == 0 ? 1 : static_cast<LONG>(show_until_ - now);
      const bool japanese =
          on && (status.mode() == commands::HIRAGANA ||
                 status.mode() == commands::FULL_KATAKANA ||
                 status.mode() == commands::HALF_KATAKANA);
      // Bits: 1 = not in Japanese, 2 = not in English.
      const DWORD hidden = GetKombuDword(L"ModeIndicatorHidden", 0);
      if (remaining <= 0 || (japanese && (hidden & 1)) ||
          (!japanese && (hidden & 2))) {
        HideIndicator();
        return;
      }
      const int index = (kombu_style == 2 ? 2 : 0) + (on ? 1 : 0);
      if (!marks_[index]) {
        marks_[index].reset(kombu_style == 2 ? CreateIconMark(on)
                                             : CreateTextMark(on));
      }
      current_image_ = marks_[index].get();
      if (current_image_ == nullptr) {
        HideIndicator();
        return;
      }
      base_alpha_ = static_cast<BYTE>(opacity * 255 / 100);
      alpha_ = base_alpha_;
      showing_kombu_mark_ = true;
      // Right beside the cursor, centered on the line.
      BITMAP bm = {};
      ::GetObject(current_image_, sizeof(bm), &bm);
      const CRect& caret = indicator_layout.window_rect;
      const int gap = static_cast<int>(dpi_scaling_ * 3.0);
      top_left_ = CPoint(caret.right + gap,
                         caret.top + (caret.Height() - bm.bmHeight) / 2);
      UpdateWindow();
      if (show_time != 0) {
        SetTimer(kTimerEventFadeStart, static_cast<UINT>(remaining));
      }
      return;
    }

    alpha_ = 255;
    base_alpha_ = 255;
    showing_kombu_mark_ = false;
    current_image_ = sprites_[commands::DIRECT].bitmap.get();
    CPoint offset = sprites_[commands::DIRECT].offset;
    if (!status.has_activated() || !status.has_mode() || !status.activated()) {
      current_image_ = sprites_[commands::DIRECT].bitmap.get();
      offset = sprites_[commands::DIRECT].offset;
    } else {
      const int mode = status.mode();
      switch (mode) {
        case commands::HIRAGANA:
        case commands::FULL_KATAKANA:
        case commands::HALF_ASCII:
        case commands::FULL_ASCII:
        case commands::HALF_KATAKANA:
          current_image_ = sprites_[mode].bitmap.get();
          offset = sprites_[mode].offset;
          break;
      }
    }
    if (current_image_ == nullptr) {
      HideIndicator();
      return;
    }
    top_left_ = CPoint(indicator_layout.window_rect.left - offset.x,
                       indicator_layout.window_rect.bottom - offset.y);
    UpdateWindow();

    // Start fading out.
    SetTimer(kTimerEventFadeStart, kStartFadingOutDelay);
  }

  // Kombu: "あ" / "A" on a dark rounded square.
  HBITMAP CreateTextMark(bool on) {
    BalloonImage::BalloonImageInfo info;
    LOGFONT logfont = GetMessageBoxLogFont(::GetDpiForSystem());
    info.label_font = mozc::win32::WideToUtf8(logfont.lfFaceName);
    info.label = on ? "あ" : "A";
    info.label_size = 9;
    info.label_color = RGBColor(255, 255, 255);
    int r = 60, g = 60, b = 60;
    GetKombuMarkColor(mark_color_, &r, &g, &b);
    info.frame_color = RGBColor(r, g, b);
    info.inside_color = RGBColor(r, g, b);
    info.blur_color = RGBColor(0, 0, 0);
    info.blur_alpha = 0.0;
    info.blur_sigma = 0.0;
    info.blur_offset_x = 0;
    info.blur_offset_y = 0;
    info.rect_width = ceil(dpi_scaling_ * 18.0);
    info.rect_height = ceil(dpi_scaling_ * 17.0);
    info.frame_thickness = 0.0;
    info.corner_radius = dpi_scaling_ * 4.0;
    info.tail_height = 0.0;
    info.tail_width = 0.0;
    CPoint unused_offset;
    return BalloonImage::Create(info, &unused_offset);
  }

  // Kombu: the product icon; gray in direct input.
  HBITMAP CreateIconMark(bool on) {
    const int size = static_cast<int>(ceil(dpi_scaling_ * 14.0));
    wil::unique_hicon icon(static_cast<HICON>(::LoadImageW(
        ::GetModuleHandleW(nullptr), MAKEINTRESOURCEW(IDI_KOMBU), IMAGE_ICON,
        size, size, LR_DEFAULTCOLOR)));
    if (!icon) {
      return nullptr;
    }
    BITMAPINFO bmi = {};
    bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bmi.bmiHeader.biWidth = size;
    bmi.bmiHeader.biHeight = -size;  // top-down
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    void* bits = nullptr;
    HBITMAP bitmap =
        ::CreateDIBSection(nullptr, &bmi, DIB_RGB_COLORS, &bits, nullptr, 0);
    if (bitmap == nullptr || bits == nullptr) {
      return nullptr;
    }
    {
      wil::unique_hdc dc(::CreateCompatibleDC(nullptr));
      wil::unique_select_object old = wil::SelectObject(dc.get(), bitmap);
      ::DrawIconEx(dc.get(), 0, 0, icon.get(), size, size, 0, nullptr,
                   DI_NORMAL);
    }
    ::GdiFlush();
    // DrawIconEx leaves premultiplied pixels with alpha for 32-bit icons.
    uint8_t* p = static_cast<uint8_t*>(bits);
    for (int i = 0; i < size * size; ++i, p += 4) {
      if (!on) {
        const int gray = (p[0] * 11 + p[1] * 59 + p[2] * 30) / 100;
        p[0] = p[1] = p[2] = static_cast<uint8_t>(gray / 2);
        p[3] = static_cast<uint8_t>(p[3] / 2);
      }
    }
    // Cut off the transparent margin so that the mark sits by the cursor.
    const uint32_t* px = static_cast<const uint32_t*>(bits);
    int left = size, top = size, right = -1, bottom = -1;
    for (int y = 0; y < size; ++y) {
      for (int x = 0; x < size; ++x) {
        if ((px[y * size + x] >> 24) != 0) {
          left = std::min(left, x);
          top = std::min(top, y);
          right = std::max(right, x);
          bottom = std::max(bottom, y);
        }
      }
    }
    if (right < 0) {
      ::DeleteObject(bitmap);
      return nullptr;
    }
    const int w = right - left + 1;
    const int h = bottom - top + 1;
    // Put the icon on a white rounded square with a thin frame, so that
    // it stands out over text.
    const int pad = std::max(1, static_cast<int>(dpi_scaling_ + 0.5));
    const int frame = std::max(1, static_cast<int>(dpi_scaling_ + 0.5));
    // Frame color: the icon's average color, lightened (green for hiragana,
    // gray for direct input).
    uint32_t frame_color = 0xffb4b4b4u;
    {
      int64_t sr = 0, sg = 0, sb = 0, n = 0;
      for (int y = top; y <= bottom; ++y) {
        for (int x = left; x <= right; ++x) {
          const uint32_t c = px[y * size + x];
          const int a = c >> 24;
          if (a < 128) {
            continue;
          }
          sb += (c & 0xff) * 255 / a;
          sg += ((c >> 8) & 0xff) * 255 / a;
          sr += ((c >> 16) & 0xff) * 255 / a;
          ++n;
        }
      }
      if (n > 0) {
        auto light = [](int64_t v) {
          return static_cast<uint32_t>(std::min<int64_t>(v * 6 / 10 + 102, 255));
        };
        frame_color = 0xff000000u | (light(sr / n) << 16) |
                      (light(sg / n) << 8) | light(sb / n);
      }
      int r = 0, g = 0, b = 0;
      if (GetKombuMarkColor(mark_color_, &r, &g, &b)) {
        frame_color = 0xff000000u | (static_cast<uint32_t>(r) << 16) |
                      (static_cast<uint32_t>(g) << 8) |
                      static_cast<uint32_t>(b);
      }
    }
    const int box = std::max(w, h) + 2 * (pad + frame);
    const int ow = box;
    const int oh = box;
    const int radius = static_cast<int>(dpi_scaling_ * 3.0 + 0.5);
    bmi.bmiHeader.biWidth = ow;
    bmi.bmiHeader.biHeight = -oh;
    void* out_bits = nullptr;
    HBITMAP out = ::CreateDIBSection(nullptr, &bmi, DIB_RGB_COLORS, &out_bits,
                                     nullptr, 0);
    if (out == nullptr || out_bits == nullptr) {
      return bitmap;
    }
    const int ox = (ow - w) / 2;
    const int oy = (oh - h) / 2;
    // Distance-based rounded square: 0 inside, grows outside the corners.
    auto outside = [&](int x, int y, int inset) {
      const int lo = inset + radius;
      const int hi_x = ow - 1 - inset - radius;
      const int hi_y = oh - 1 - inset - radius;
      const int dx = x < lo ? lo - x : (x > hi_x ? x - hi_x : 0);
      const int dy = y < lo ? lo - y : (y > hi_y ? y - hi_y : 0);
      return dx * dx + dy * dy > radius * radius;
    };
    uint32_t* dst = static_cast<uint32_t*>(out_bits);
    for (int y = 0; y < oh; ++y) {
      for (int x = 0; x < ow; ++x) {
        uint32_t c = 0;
        if (!outside(x, y, 0)) {
          // Frame, then the white inside.
          c = outside(x, y, frame) ? frame_color : 0xffffffffu;
          const int ix = x - ox;
          const int iy = y - oy;
          if (ix >= 0 && iy >= 0 && ix < w && iy < h) {
            const uint32_t icon = px[(top + iy) * size + (left + ix)];
            const int a = icon >> 24;
            // Icon (premultiplied) over the opaque background.
            const int b = (icon & 0xff) + (c & 0xff) * (255 - a) / 255;
            const int g = ((icon >> 8) & 0xff) +
                          ((c >> 8) & 0xff) * (255 - a) / 255;
            const int r = ((icon >> 16) & 0xff) +
                          ((c >> 16) & 0xff) * (255 - a) / 255;
            c = 0xff000000u |
                (static_cast<uint32_t>(std::min(r, 255)) << 16) |
                (static_cast<uint32_t>(std::min(g, 255)) << 8) |
                static_cast<uint32_t>(std::min(b, 255));
          }
        }
        dst[y * ow + x] = c;
      }
    }
    ::DeleteObject(bitmap);
    return out;
  }

  void HideIndicator() {
    KillTimer(kTimerEventFading);
    KillTimer(kTimerEventFadeStart);
    ShowWindow(SW_HIDE);
    showing_kombu_mark_ = false;
  }

  void ForgetKombuMode() { has_last_key_ = false; }

  void HideKombuMark() {
    if (showing_kombu_mark_) {
      HideIndicator();
    }
  }

 private:
  void UpdateWindow() {
    BITMAP bm = {};
    ::GetObject(current_image_, sizeof(bm), &bm);
    CSize size(bm.bmWidth, bm.bmHeight);

    wil::unique_hdc dc(::CreateCompatibleDC(nullptr));

    // Fading out animation.
    CPoint top_left = top_left_;
    top_left.y += (base_alpha_ - alpha_) / 32;

    CPoint src_left_top(0, 0);
    BLENDFUNCTION func = {AC_SRC_OVER, 0, alpha_, AC_SRC_ALPHA};

    {
      wil::unique_select_object old_bitmap =
          wil::SelectObject(dc.get(), current_image_);
      ::UpdateLayeredWindow(m_hWnd, nullptr, &top_left, &size, dc.get(),
                            &src_left_top, 0, &func, ULW_ALPHA);
    }
    ShowWindow(SW_SHOWNA);
  }

  LRESULT OnCreate(LPCREATESTRUCT create_struct) {
    EnableOrDisableWindowForWorkaround();
    constexpr int kModes[] = {
        commands::DIRECT,     commands::HIRAGANA,   commands::FULL_KATAKANA,
        commands::HALF_ASCII, commands::FULL_ASCII, commands::HALF_KATAKANA,
    };
    for (size_t i = 0; i < std::size(kModes); ++i) {
      LoadSprite(kModes[i]);
    }
    return 1;
  }

  void OnTimer(UINT_PTR event_id) {
    switch (event_id) {
      case kTimerEventFadeStart:
        KillTimer(kTimerEventFadeStart);
        SetTimer(kTimerEventFading, kFadingOutInterval);
        break;
      case kTimerEventFading:
        alpha_ = std::max<int>(alpha_ - kFadingOutAlphaDelta, 0);
        if (alpha_ == 0) {
          KillTimer(kTimerEventFading);
        }
        UpdateWindow();
        break;
    }
  }

  void OnSettingChange(UINT flags, LPCTSTR /*lpszSection*/) {
    switch (flags) {
      case SPI_SETACTIVEWINDOWTRACKING:
        EnableOrDisableWindowForWorkaround();
        [[fallthrough]];
      default:
        // We ignore other changes.
        break;
    }
  }

  void EnableOrDisableWindowForWorkaround() {
    // Disable the window if SPI_GETACTIVEWINDOWTRACKING is enabled.
    // See b/2317702 for details.
    // TODO(yukawa): Support mouse operations before we add a GUI feature which
    //   requires UI interaction by mouse and/or touch. (b/2954874)
    BOOL is_tracking_enabled = FALSE;
    if (::SystemParametersInfo(SPI_GETACTIVEWINDOWTRACKING, 0,
                               &is_tracking_enabled, 0)) {
      EnableWindow(!is_tracking_enabled);
    }
  }

  void LoadSprite(int mode) {
    BalloonImage::BalloonImageInfo info;
    LOGFONT logfont = GetMessageBoxLogFont(::GetDpiForSystem());
    info.label_font = mozc::win32::WideToUtf8(logfont.lfFaceName);

    info.frame_color = RGBColor(1, 122, 204);
    info.blur_color = RGBColor(1, 122, 204);
    info.rect_width = ceil(dpi_scaling_ * 45.0);   // snap to pixel alignment
    info.rect_height = ceil(dpi_scaling_ * 45.0);  // snap to pixel alignment
    info.corner_radius = dpi_scaling_ * 0.0;
    info.tail_height = dpi_scaling_ * 5.0;
    info.tail_width = dpi_scaling_ * 10.0;
    info.blur_sigma = dpi_scaling_ * 3.0;
    info.blur_alpha = 0.5;
    info.frame_thickness = dpi_scaling_ * 1.0;
    info.label_size = 13.0;  // no need to be scaled.
    info.label_color = RGBColor(0, 0, 0);
    info.blur_offset_x = 0;
    info.blur_offset_y = 0;

    switch (mode) {
      case commands::DIRECT:
        info.blur_sigma = dpi_scaling_ * 0.0;
        info.frame_color = RGBColor(186, 186, 186);
        info.label_color = RGBColor(0, 0, 0);
        info.blur_sigma = dpi_scaling_ * 0.0;
        info.frame_thickness = dpi_scaling_ * 1.0;
        info.corner_radius = dpi_scaling_ * 0.0;
        info.blur_offset_x = 0;
        info.blur_offset_y = 0;
        info.label = "A";
        break;
      case commands::HIRAGANA:
        info.label = "あ";
        break;
      case commands::FULL_KATAKANA:
        info.label = "ア";
        break;
      case commands::HALF_ASCII:
        info.label = "_A";
        break;
      case commands::FULL_ASCII:
        info.label = "Ａ";
        break;
      case commands::HALF_KATAKANA:
        info.label = "_ｱ";
        break;
    }
    if (!info.label.empty()) {
      sprites_[mode].bitmap.reset(
          BalloonImage::Create(info, &sprites_[mode].offset));
    }
  }

  inline LRESULT OnCreate(UINT msg_id, WPARAM wparam, LPARAM lparam,
                          BOOL& handled) {
    return static_cast<LRESULT>(
        OnCreate(reinterpret_cast<LPCREATESTRUCT>(lparam)));
  }
  inline LRESULT OnTimer(UINT msg_id, WPARAM wparam, LPARAM lparam,
                         BOOL& handled) {
    OnTimer(static_cast<UINT_PTR>(wparam));
    return 0;
  }
  inline LRESULT OnSettingChange(UINT msg_id, WPARAM wparam, LPARAM lparam,
                                 BOOL& handled) {
    OnSettingChange(static_cast<UINT>(wparam),
                    reinterpret_cast<LPCTSTR>(lparam));
    return 0;
  }

  // Kombu marks: [text off, text on, icon off, icon on].
  wil::unique_hbitmap marks_[4];
  bool showing_kombu_mark_ = false;
  bool has_last_key_ = false;
  uint64_t last_key_ = 0;
  DWORD show_until_ = 0;
  DWORD mark_color_ = 0;
  BYTE base_alpha_ = 255;
  HBITMAP current_image_;
  CPoint top_left_;
  BYTE alpha_;
  double dpi_scaling_;
  std::vector<Sprite> sprites_;
};

IndicatorWindow::IndicatorWindow() : impl_(new WindowImpl) {}

IndicatorWindow::~IndicatorWindow() { impl_->DestroyWindow(); }

void IndicatorWindow::Initialize() {
  impl_->Create(nullptr);
  impl_->ShowWindow(SW_HIDE);
}

void IndicatorWindow::Destroy() { impl_->DestroyWindow(); }

void IndicatorWindow::OnUpdate(const commands::RendererCommand& command,
                               LayoutManager* layout_manager) {
  impl_->OnUpdate(command, layout_manager);
}

void IndicatorWindow::Hide() { impl_->HideIndicator(); }

void IndicatorWindow::HideKombuMark() { impl_->HideKombuMark(); }

void IndicatorWindow::ForgetKombuMode() { impl_->ForgetKombuMode(); }

}  // namespace win32
}  // namespace renderer
}  // namespace mozc
