#include "psycho_fit_submit.h"
#include <cassert>
using namespace mkwvk::psycho_fit;
int main() {
    OrderedWrite fit, aa;
    assert(!fit.ready(true) && !fit.ready(false));
    fit.recorded();
    assert(!fit.ready(true) && fit.ready(false));
    fit.finish(false);
    assert(!fit.ready(true) && !fit.ready(false));
    aa.finish(true);
    assert(!aa.ready(true) && !aa.ready(false));
    fit.reset();
    fit.recorded();
    fit.finish(true);
    assert(fit.ready(true) && fit.ready(false));
    if (fit.ready(true)) aa.recorded();
    assert(aa.ready(false) && !aa.ready(true));
    aa.finish(true);
    assert(aa.ready(true));
    aa.reset();
    assert(!aa.ready(true) && !aa.ready(false));
}
