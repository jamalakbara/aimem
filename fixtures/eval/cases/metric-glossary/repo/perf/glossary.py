"""Static metric definitions, one map per platform. The single source of
metric definition text (also used by report data, see report_data.py).

Keys are internal platform ids; values map metric code -> definition text.
An empty string means no definition has been written yet.
"""

GLOSSARY = {
    "meta": {
        "spend": "Estimated total amount spent on the campaign, ad set or ad during its schedule.",
        "reach": "Number of accounts that saw the ad at least once.",
        "impressions": "Number of times the ad was shown on screen.",
        "ctr": "Clicks divided by impressions.",
        "frequency": "",
        "roas": "Purchase value divided by spend.",
    },
    "tiktok": {
        "spend": "Total cost of the ads in the period.",
        "clicks": "Clicks on the ad that lead to a destination.",
        "profile_visits": "",
        "video_views_p50": "Views that reached 50% of the video.",
    },
    "google_ads": {
        "cost_micros": "Cost in micros of the account currency.",
        "impression_abs_top": "",
        "conversions": "Number of conversion actions counted.",
    },
    "shopee": {
        "spend": "Ad spend on Shopee Ads.",
        "gmv": "Gross merchandise value attributed to ads.",
    },
}
