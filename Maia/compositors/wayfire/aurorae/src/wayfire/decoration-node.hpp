#pragma once

#include "core/app-icons.hpp"
#include "core/decoration-painter.hpp"
#include "core/settings.hpp"
#include "core/theme.hpp"

#include <wayfire/plugins/common/cairo-util.hpp>
#include <wayfire/scene-input.hpp>
#include <wayfire/scene-render.hpp>
#include <wayfire/scene.hpp>
#include <wayfire/toplevel-view.hpp>

#include <map>
#include <memory>
#include <optional>

namespace aurorae::plugin
{
/** What all decorations share: the theme and the user's settings. */
struct Context
{
    std::shared_ptr<const Theme> theme;
    Settings settings;
    std::shared_ptr<AppIcons> icons;
};

// Decoration margins (borders) of a toplevel in the given state.
wf::decoration_margins_t decoration_margins(const Context& ctx, const wf::toplevel_state_t& state);

/**
 * The decoration of one window: a scene node drawn behind the window's
 * surfaces, which also takes the pointer and touch input on the frame.
 *
 * Node coordinates have their origin at the client area's top-left corner,
 * so the decoration (its "decoration coordinates" origin) sits at
 * (-borders.left, -borders.top) and the shadow padding further out.
 *
 * Drawing is a list of textured quads from the theme's shared texture cache.
 * The list is built once per state change and output scale; a frame then
 * costs one add_texture() per visible quad and no rasterization at all.
 */
class DecorationNode final : public wf::scene::node_t, public wf::pointer_interaction_t,
    public wf::touch_interaction_t
{
  public:
    // Call update() once the node is owned by a shared_ptr.
    DecorationNode(wayfire_toplevel_view view, std::shared_ptr<const Context> context);

    // Re-reads the view's state (size, activation, maximization, ...).
    void update();
    void title_changed();
    void icon_changed();

    // wf::scene::node_t
    wf::geometry_t get_bounding_box() override;
    std::optional<wf::scene::input_node_t> find_node_at(const wf::pointf_t& at) override;
    void gen_render_instances(std::vector<wf::scene::render_instance_uptr>& instances,
        wf::scene::damage_callback push_damage, wf::output_t *output) override;
    std::string stringify() const override;

    wf::pointer_interaction_t& pointer_interaction() override
    {
        return *this;
    }

    wf::touch_interaction_t& touch_interaction() override
    {
        return *this;
    }

    // wf::pointer_interaction_t
    void handle_pointer_enter(wf::pointf_t position) override;
    void handle_pointer_leave() override;
    void handle_pointer_motion(wf::pointf_t position, uint32_t time_ms) override;
    void handle_pointer_button(const wlr_pointer_button_event& event) override;

    // wf::touch_interaction_t
    void handle_touch_down(uint32_t time_ms, int finger_id, wf::pointf_t position) override;
    void handle_touch_up(uint32_t time_ms, int finger_id, wf::pointf_t lift_off_position) override;
    void handle_touch_motion(uint32_t time_ms, int finger_id, wf::pointf_t position) override;

    // Used by the render instance.
    wf::region_t visible_region() const;
    void render(const wf::scene::render_instruction_t& data);

  private:
    struct ScaledItems
    {
        bool frame_valid   = false;
        bool buttons_valid = false;
        std::vector<DrawItem> frame;
        std::vector<DrawItem> buttons;
    };

    struct Caption
    {
        std::string text;
        CaptionStyle style;
        double text_width = 0; // unelided, logical pixels
        SizeF rendered_for;     // caption rect size the image was made for
        double x = 0;           // image offset inside the caption rect
        Size size_px;
        wf::owned_texture_t texture;
    };

    DecorationScene scene() const;
    ScaledItems& items_for(double scale);
    Caption& caption_for(double scale);

    PointF to_decoration(wf::pointf_t node_point) const;
    wf::geometry_t to_node_box(const RectF& decoration_rect) const;
    void damage_decoration_rect(const RectF& rect);
    void damage_all();
    void invalidate(bool frame, bool buttons);

    void pointer_moved(PointF point);
    void pointer_pressed(uint32_t button, uint32_t time_ms);
    void pointer_released(uint32_t button);
    void set_hovered(int button, PointF point);
    void update_pointer_states();

    std::weak_ptr<wf::toplevel_view_interface_t> weak_view;
    std::shared_ptr<const Context> ctx;

    bool hidden = false; // fullscreen
    WindowState state;
    DecorationGeometry geometry;

    // Pointer state
    std::vector<ButtonPointerState> pointer;
    int hovered = -1;
    int pressed = -1;
    std::array<bool, 2> group_hovered{false, false};
    std::optional<PointF> title_press;
    uint32_t last_title_click_ms = 0;
    PointF cursor;

    std::map<double, ScaledItems> scaled_items;
    std::map<double, Caption> captions;
};
} // namespace aurorae::plugin
