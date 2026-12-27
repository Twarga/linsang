#include <math.h>

double __wrap_sinh(double x) {
    return 0.5 * (expm1(x) - expm1(-x));
}

double __wrap_cosh(double x) {
    return 0.5 * (exp(x) + exp(-x));
}
