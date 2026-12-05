#include "decoration-node.hpp"
#include "gpu-texture.hpp"
#include "window-actions.hpp"

#include <linux/input-event-codes.h>

#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/opengl.hpp>
#include <wayfire/render.hpp>
#include <wayfire/toplevel.hpp>
#include <wayfire/window-manager.hpp>

#include <cairo.h>
#include <cmath>

namespace aurorae::plugin
{
namespace
{
// QStyleHints defaults that KWin's title bar handling uses.
constexpr uint32_t DOUBLE_CLICK_MS = 400;
constexpr double START_DRAG_DISTANCE = 4;

// Keep cached draw lists for at most this many output scales per window.
constexpr size_t MAX_CACHED_SCALES = 4;

bool same_state(const WindowState& a, const WindowState& b)
{
    if ((a.client != b.client) || (a.active != b.active) || (a.maximized != b.maximized) ||
        (a.resizable != b.resizable))
    {
        return false;
    }

    for (size_t i = 0; i < a.buttons.size(); ++i)
    {
        const auto& x = a.buttons[i];
        const auto& y = b.buttons[i];
        if ((x.visible != y.visible) || (x.enabled != y.enabled) || (x.checked != y.checked))
        {
            return false;
        }
    }

    return true;
}

bool intersects(const wlr_fbox& a, const pixman_box32_t& b)
{
    return (a.x < b.x2) && (b.x1 < a.x + a.width) && (a.y < b.y2) && (b.y1 < a.y + a.height);
}

class RenderInstance : public wf::scene::render_instance_t
{
  public:
    RenderInstance(DecorationNode *node, wf::scene::damage_callback push_damage) :
        self(std::dynamic_pointer_cast<DecorationNode>(node->shared_from_this())),
        push_damage(std::move(push_damage))
    {
        node->connect(&on_damage);
    }

    void schedule_instructions(std::vector<wf::scene::render_instruction_t>& instructions,
        const wf::render_target_t& target, wf::region_t& damage) override
    {
        // Never over the client area: KWin does not draw decorations there
        // either, which matters for translucent windows.
        wf::region_t ours = damage & self->visible_region();
        if (!ours.empty())
        {
            instructions.push_back(wf::scene::render_instruction_t{
                .instance = this,
                .target   = target,
                .damage   = std::move(ours),
            });
        }
    }

    void render(const wf::scene::render_instruction_t& data) override
    {
        self->render(data);
    }

  private:
    std::shared_ptr<DecorationNode> self;
    wf::scene::damage_callback push_damage;
    wf::signal::connection_t<wf::scene::node_damage_signal> on_damage = [this] (auto *ev)
    {
        push_damage(ev->region);
    };
};
} // namespace

wf::decoration_margins_t decoration_margins(const Context& ctx, const wf::toplevel_state_t& state)
{
    if (state.fullscreen)
    {
        return {0, 0, 0, 0};
    }

    const double factor = ctx.settings.button_size_factor;
    const Margins m = is_maximized(state) ? ctx.theme->maximized_borders(factor) :
        ctx.theme->borders(ctx.settings.border_size, factor);
    return {qround(m.left), qround(m.right), qround(m.bottom), qround(m.top)};
}

DecorationNode::DecorationNode(wayfire_toplevel_view view, std::shared_ptr<const Context> context) :
    wf::scene::node_t(false),
    weak_view(view->weak_from_this()),
    ctx(std::move(context))
{}

std::string DecorationNode::stringify() const
{
    return "aurorae-decoration " + ctx->theme->name();
}

// ---------------------------------------------------------------------------
// State

void DecorationNode::update()
{
    auto view = weak_view.lock();
    if (!view)
    {
        return;
    }

    const auto& current = view->toplevel()->current();
    const auto& m = current.margins;

    WindowState next;
    next.client = {
        double(std::max(0, current.geometry.width - m.left - m.right)),
        double(std::max(0, current.geometry.height - m.top - m.bottom)),
    };
    next.active    = view->activated;
    next.maximized = is_maximized(current);
    next.resizable = !next.maximized && !has_fixed_size(view);
    next.buttons   = button_availability(view);

    const bool now_hidden = current.fullscreen;
    if ((now_hidden == hidden) && same_state(next, state) && !geometry.size.empty())
    {
        return;
    }

    damage_all();
    hidden = now_hidden;
    state  = next;

    const auto old_buttons = geometry.buttons;
    geometry = compute_geometry(*ctx->theme, ctx->settings, state);

    // Pointer state refers to buttons by index; drop it if the set changed.
    bool same_buttons = old_buttons.size() == geometry.buttons.size();
    for (size_t i = 0; same_buttons && i < old_buttons.size(); ++i)
    {
        same_buttons = old_buttons[i].type == geometry.buttons[i].type;
    }

    if (!same_buttons)
    {
        hovered = pressed = -1;
    }

    pointer.assign(geometry.buttons.size(), {});
    update_pointer_states();
    invalidate(true, true);
    damage_all();
}

void DecorationNode::title_changed()
{
    damage_decoration_rect(geometry.caption);
}

void DecorationNode::icon_changed()
{
    invalidate(false, true);
    damage_decoration_rect(geometry.groups[0].united(geometry.groups[1]));
}

void DecorationNode::invalidate(bool frame, bool buttons)
{
    for (auto& [scale, items] : scaled_items)
    {
        items.frame_valid   &= !frame;
        items.buttons_valid &= !buttons;
    }
}

// ---------------------------------------------------------------------------
// Coordinates and damage

PointF DecorationNode::to_decoration(wf::pointf_t p) const
{
    return {p.x + geometry.borders.left, p.y + geometry.borders.top};
}

wf::geometry_t DecorationNode::to_node_box(const RectF& r) const
{
    const double x = r.x - geometry.borders.left;
    const double y = r.y - geometry.borders.top;
    const int left = int(std::floor(x));
    const int top  = int(std::floor(y));
    return {left, top, int(std::ceil(x + r.width)) - left, int(std::ceil(y + r.height)) - top};
}

void DecorationNode::damage_decoration_rect(const RectF& rect)
{
    if (!rect.empty())
    {
        wf::scene::damage_node(shared_from_this(), wf::region_t{to_node_box(rect)});
    }
}

void DecorationNode::damage_all()
{
    damage_decoration_rect(geometry.bounds.united(geometry.frame));
}

wf::geometry_t DecorationNode::get_bounding_box()
{
    if (hidden)
    {
        return {0, 0, 0, 0};
    }

    return to_node_box(geometry.bounds.united(geometry.frame));
}

wf::region_t DecorationNode::visible_region() const
{
    if (hidden)
    {
        return {};
    }

    wf::region_t region{to_node_box(geometry.frame.united({0, 0, geometry.size.width, geometry.size.height}))};
    region ^= to_node_box(geometry.client);
    return region;
}

// ---------------------------------------------------------------------------
// Rendering

DecorationScene DecorationNode::scene() const
{
    return DecorationScene{*ctx->theme, ctx->settings, geometry, state.active, state.maximized, pointer, nullptr};
}

DecorationNode::ScaledItems& DecorationNode::items_for(double scale)
{
    if ((scaled_items.size() >= MAX_CACHED_SCALES) && !scaled_items.count(scale))
    {
        scaled_items.clear();
    }

    auto& items = scaled_items[scale];
    if (!items.frame_valid)
    {
        items.frame.clear();
        append_frame_items(items.frame, scene(), scale, {0, 0});
        items.frame_valid = true;
    }

    if (!items.buttons_valid)
    {
        DecorationScene s = scene();
        if (!ctx->theme->button(ButtonType::Menu))
        {
            if (auto view = weak_view.lock())
            {
                for (const auto& b : geometry.buttons)
                {
                    if (b.type == ButtonType::Menu)
                    {
                        const int side = qround(std::min(b.rect.width, b.rect.height) * scale);
                        s.icon = ctx->icons->icon(view->get_app_id(), side);
                    }
                }
            }
        }

        items.buttons.clear();
        append_button_items(items.buttons, s, scale, {0, 0});
        items.buttons_valid = true;
    }

    return items;
}

DecorationNode::Caption& DecorationNode::caption_for(double scale)
{
    auto& caption = captions[scale];
    auto view = weak_view.lock();
    if (!view || geometry.caption.empty())
    {
        caption.texture = {};
        return caption;
    }

    const std::string text = view->get_title();
    const CaptionStyle style = caption_style(*ctx->theme, ctx->settings, state.active);
    const SizeF rect{geometry.caption.width, geometry.caption.height};
    bool stale = (caption.text != text) || !(caption.style == style);
    if (stale)
    {
        caption.text  = text;
        caption.style = style;
        caption.text_width = caption_text_width(text, style);
    }

    // A title that fits looks the same at any caption width (only its
    // offset changes), so resizing does not re-render it.
    const bool fits = caption.text_width <= rect.width;
    const bool fitted_before = caption.text_width <= caption.rendered_for.width;
    stale |= rect.height != caption.rendered_for.height;
    stale |= fits ? !fitted_before : (rect.width != caption.rendered_for.width);
    if (!stale && (style.halign == HAlign::Left || !fits))
    {
        return caption;
    }

    if (!stale)
    {
        // Same image, new position (centered or right-aligned title).
        const double free = rect.width - caption.size_px.width / scale;
        caption.x = std::round((style.halign == HAlign::Center ? free / 2.0 : free) * scale) / scale;
        caption.rendered_for = rect;
        return caption;
    }

    auto image = render_caption(text, style, rect, scale);
    caption.x = image.x;
    caption.rendered_for = rect;
    caption.size_px = image.surface ? Size{cairo_image_surface_get_width(image.surface.get()),
        cairo_image_surface_get_height(image.surface.get())} : Size{};
    caption.texture = image.surface ? wf::owned_texture_t{image.surface.get()} : wf::owned_texture_t{};
    return caption;
}

void DecorationNode::render(const wf::scene::render_instruction_t& data)
{
    if (hidden)
    {
        return;
    }

    const double scale  = data.target.scale;
    const auto extents  = data.damage.get_extents();
    const double origin_x = -geometry.borders.left;
    const double origin_y = -geometry.borders.top;

    auto draw = [&] (const DrawItem& item)
    {
        const wlr_fbox dst{
            origin_x + item.dst.x / scale, origin_y + item.dst.y / scale,
            item.dst.width / scale, item.dst.height / scale,
        };
        if (!intersects(dst, extents))
        {
            return;
        }

        if (wlr_texture *texture = gpu_texture(*item.raster))
        {
            wf::texture_t tex{texture};
            tex.source_box  = wlr_fbox{item.src.x, item.src.y, item.src.width, item.src.height};
            tex.filter_mode = WLR_SCALE_FILTER_BILINEAR;
            data.pass->add_texture(tex, data.target, dst, data.damage);
        }
    };

    auto& items = items_for(scale);
    for (const auto& item : items.frame)
    {
        draw(item);
    }

    auto& caption = caption_for(scale);
    if (caption.texture.get_texture().texture)
    {
        const wlr_fbox box{
            origin_x + geometry.caption.x + caption.x, origin_y + geometry.caption.y,
            caption.size_px.width / scale, caption.size_px.height / scale,
        };
        data.pass->add_texture(caption.texture.get_texture(), data.target, box, data.damage);
    }

    for (const auto& item : items.buttons)
    {
        draw(item);
    }
}

void DecorationNode::gen_render_instances(std::vector<wf::scene::render_instance_uptr>& instances,
    wf::scene::damage_callback push_damage, wf::output_t*)
{
    instances.push_back(std::make_unique<RenderInstance>(this, push_damage));
}

// ---------------------------------------------------------------------------
// Input

std::optional<wf::scene::input_node_t> DecorationNode::find_node_at(const wf::pointf_t& at)
{
    auto view = weak_view.lock();
    if (hidden || !view || !view->is_mapped())
    {
        return std::nullopt;
    }

    const PointF p = to_decoration(at);
    if (!geometry.bounds.contains(p) ||
        (hit_test(geometry, ctx->settings, state.resizable, p).kind == HitResult::Kind::None))
    {
        return std::nullopt;
    }

    return wf::scene::input_node_t{.node = this, .local_coords = at};
}

void DecorationNode::update_pointer_states()
{
    const bool group_hover = ctx->theme->config().button_group_hover;
    for (size_t i = 0; i < geometry.buttons.size(); ++i)
    {
        const ButtonPointerState next{
            int(i) == hovered || (group_hover && group_hovered[geometry.buttons[i].group]),
            int(i) == pressed,
        };
        if ((next.hovered != pointer[i].hovered) || (next.pressed != pointer[i].pressed))
        {
            pointer[i] = next;
            invalidate(false, true);
            damage_decoration_rect(geometry.buttons[i].rect);
        }
    }
}

void DecorationNode::set_hovered(int button, PointF point)
{
    hovered = button;
    for (int g = 0; g < 2; ++g)
    {
        group_hovered[g] = !geometry.groups[g].empty() && geometry.groups[g].contains(point);
    }

    update_pointer_states();
}

void DecorationNode::pointer_moved(PointF point)
{
    cursor = point;
    const HitResult hit = hit_test(geometry, ctx->settings, state.resizable, point);
    set_hovered(hit.kind == HitResult::Kind::Button ? hit.button : -1, point);

    wf::get_core().set_cursor(hit.kind == HitResult::Kind::Resize ?
        wlr_xcursor_get_resize_name(wlr_edges(hit.edges)) : "default");

    // Dragging the title bar moves the window.
    if (title_press && (std::hypot(point.x - title_press->x, point.y - title_press->y) >= START_DRAG_DISTANCE))
    {
        title_press.reset();
        if (auto view = weak_view.lock())
        {
            wf::get_core().default_wm->move_request(view);
        }
    }
}

void DecorationNode::pointer_pressed(uint32_t button, uint32_t time_ms)
{
    auto view = weak_view.lock();
    if (!view)
    {
        return;
    }

    const HitResult hit = hit_test(geometry, ctx->settings, state.resizable, cursor);
    switch (hit.kind)
    {
      case HitResult::Kind::Button:
        pressed = hit.button;
        update_pointer_states();
        break;

      case HitResult::Kind::TitleBar:
        if (button == BTN_LEFT)
        {
            if (last_title_click_ms && (time_ms - last_title_click_ms <= DOUBLE_CLICK_MS))
            {
                last_title_click_ms = 0;
                title_press.reset();
                toggle_maximize(view);
            } else
            {
                last_title_click_ms = time_ms ? time_ms : 1;
                title_press = cursor;
            }
        } else if (button == BTN_RIGHT)
        {
            show_window_menu(view, {int(cursor.x - geometry.borders.left), int(cursor.y - geometry.borders.top)});
        }

        break;

      case HitResult::Kind::Resize:
        if (button == BTN_LEFT)
        {
            wf::get_core().default_wm->resize_request(view, hit.edges);
        }

        break;

      case HitResult::Kind::Frame:
      case HitResult::Kind::None:
        break;
    }
}

void DecorationNode::pointer_released(uint32_t button)
{
    title_press.reset();
    if (pressed < 0)
    {
        return;
    }

    const int index = pressed;
    pressed = -1;
    update_pointer_states();

    // Like any button: the click counts only if released over it.
    if ((index == hovered) && (size_t(index) < geometry.buttons.size()))
    {
        const ButtonType type = geometry.buttons[index].type;
        if (auto view = weak_view.lock())
        {
            // May close the window and destroy this node; nothing after it.
            activate_button(view, type, button);
        }
    }
}

void DecorationNode::handle_pointer_enter(wf::pointf_t position)
{
    pointer_moved(to_decoration(position));
}

void DecorationNode::handle_pointer_leave()
{
    title_press.reset();
    pressed = -1;
    set_hovered(-1, {-1e9, -1e9});
}

void DecorationNode::handle_pointer_motion(wf::pointf_t position, uint32_t)
{
    pointer_moved(to_decoration(position));
}

void DecorationNode::handle_pointer_button(const wlr_pointer_button_event& event)
{
    if (event.state == WL_POINTER_BUTTON_STATE_PRESSED)
    {
        pointer_pressed(event.button, event.time_msec);
    } else
    {
        pointer_released(event.button);
    }
}

void DecorationNode::handle_touch_down(uint32_t time_ms, int finger_id, wf::pointf_t position)
{
    if (finger_id == 0)
    {
        pointer_moved(to_decoration(position));
        pointer_pressed(BTN_LEFT, time_ms);
    }
}

void DecorationNode::handle_touch_up(uint32_t, int finger_id, wf::pointf_t)
{
    if (finger_id == 0)
    {
        pointer_released(BTN_LEFT);
        set_hovered(-1, {-1e9, -1e9});
    }
}

void DecorationNode::handle_touch_motion(uint32_t, int finger_id, wf::pointf_t position)
{
    if (finger_id == 0)
    {
        pointer_moved(to_decoration(position));
    }
}
} // namespace aurorae::plugin
