//! Inclusive times. Software kernels execute inside the LVGL command path,
//! so do not add the two groups together. Signatures follow LVGL 9.6.1.
use rs_lvgl::sys::*;
extern "C" {
    fn clock_us() -> u32;
    fn account(slot: u32, elapsed: u32);
}
macro_rules! time_call {
    ($slot:expr, $wrap:ident, $real:ident, $($arg:ident:$ty:ty),+) => {
        extern "C" {fn $real($($arg:$ty),+);}
        // SAFETY: GNU ld redirects only the matching LVGL function to this
        // wrapper. Forward the original live pointers without retaining them.
        #[no_mangle]
        unsafe extern "C" fn $wrap($($arg:$ty),+){
            if !crate::drivers::esp::profiling() {
                return $real($($arg),+);
            }
            let start=clock_us();
            $real($($arg),+);
            account($slot,clock_us().wrapping_sub(start));
        }
    };
}
time_call!(0,__wrap_lv_draw_rect,__real_lv_draw_rect,l:*mut lv_layer_t,d:*const lv_draw_rect_dsc_t,a:*const lv_area_t);
time_call!(1,__wrap_lv_draw_line,__real_lv_draw_line,l:*mut lv_layer_t,d:*const lv_draw_line_dsc_t);
time_call!(2,__wrap_lv_draw_label,__real_lv_draw_label,l:*mut lv_layer_t,d:*const lv_draw_label_dsc_t,a:*const lv_area_t);
time_call!(3,__wrap_lv_draw_triangle,__real_lv_draw_triangle,l:*mut lv_layer_t,d:*const lv_draw_triangle_dsc_t);
time_call!(4,__wrap_lv_draw_sw_fill,__real_lv_draw_sw_fill,t:*mut lv_draw_task_t,d:*mut lv_draw_fill_dsc_t,a:*const lv_area_t);
time_call!(5,__wrap_lv_draw_sw_line,__real_lv_draw_sw_line,t:*mut lv_draw_task_t,d:*const lv_draw_line_dsc_t);
time_call!(6,__wrap_lv_draw_sw_label,__real_lv_draw_sw_label,t:*mut lv_draw_task_t,d:*const lv_draw_label_dsc_t,a:*const lv_area_t);
time_call!(7,__wrap_lv_draw_sw_triangle,__real_lv_draw_sw_triangle,t:*mut lv_draw_task_t,d:*const lv_draw_triangle_dsc_t);
