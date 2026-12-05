#pragma once

#include "core/raster.hpp"

#include <wayfire/nonstd/wlroots.hpp>

namespace aurorae::plugin
{
// The GPU texture of a raster, uploaded on first use and owned by the
// raster from then on. The CPU copy is released after the upload, so each
// theme element costs GPU memory only.
wlr_texture *gpu_texture(const Raster& raster);
} // namespace aurorae::plugin
