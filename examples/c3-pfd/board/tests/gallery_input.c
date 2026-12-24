#include "../main/gallery_input.h"
#include <assert.h>
#include <stdio.h>

int main(void)
{
    gallery_key_t key = {0};
    gallery_selection_t state = {0};
    assert(!gallery_advance(&state, true, 0, 0) && state.page == 0);
    assert(!gallery_sample(&key, true, 100000)); // held at startup
    assert(!gallery_sample(&key, true, 150000));
    assert(!gallery_sample(&key, false, 170000));
    assert(!gallery_sample(&key, false, 190000));
    assert(!gallery_sample(&key, true, 210000));
    assert(!gallery_sample(&key, false, 215000));
    assert(!gallery_sample(&key, true, 220000));
    assert(!gallery_sample(&key, true, 239999));
    assert(gallery_sample(&key, true, 240000));
    assert(!gallery_sample(&key, true, 800000));
    assert(!gallery_sample(&key, false, 810000));
    assert(!gallery_sample(&key, true, 820000));
    assert(!gallery_sample(&key, true, 850000));
    assert(!gallery_sample(&key, false, 860000));
    assert(!gallery_sample(&key, false, 880000));
    assert(!gallery_sample(&key, true, 890000));
    assert(gallery_sample(&key, true, 915000));

    assert(gallery_advance(&state, false, 2, 0) && state.page == 2);
    assert(gallery_advance(&state, false, 0, '5') && state.page == 5);
    assert(gallery_advance(&state, true, 1, 0) && state.page == 0);
    assert(gallery_advance(&state, true, 1, 'A') && state.automatic);
    for (unsigned i = 0; i < 6; ++i) {
        assert(state.page == i);
        assert(!gallery_advance(&state, false, 0, 0));
        assert(gallery_advance(&state, true, 0, 0));
    }
    assert(state.page == 0);
    assert(gallery_advance(&state, true, 1, 0) && state.page == 1);
    assert(!state.automatic && !gallery_advance(&state, true, 0, 0));
    puts("Gallery button and page selection passed");
}
