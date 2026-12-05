"""Motion config for the homepage (stand-in for the site's JS motion config).

Only generic helpers so far; the Selected Works scroll effect is not specified
yet.
"""


def clamp(x, lo=0.0, hi=1.0):
    """Limit x to the range [lo, hi]."""
    return max(lo, min(hi, x))


def mix(a, b, t):
    """Linear interpolation between a and b (t = 0 gives a, t = 1 gives b)."""
    return a + (b - a) * t
