#include "gpu-texture.hpp"

#include <wayfire/plugins/common/cairo-util.hpp>

namespace aurorae::plugin
{
namespace
{
struct GpuTexture : RasterBackendData
{
    wf::owned_texture_t texture;
};
} // namespace

wlr_texture *gpu_texture(const Raster& raster)
{
    if (auto *data = dynamic_cast<GpuTexture*>(raster.backend_data()))
    {
        return data->texture.get_texture().texture;
    }

    if (!raster.surface())
    {
        return nullptr;
    }

    auto data = std::make_unique<GpuTexture>();
    data->texture = wf::owned_texture_t{raster.surface()};
    wlr_texture *texture = data->texture.get_texture().texture;
    raster.set_backend_data(std::move(data));
    raster.release_cpu_copy();
    return texture;
}
} // namespace aurorae::plugin
