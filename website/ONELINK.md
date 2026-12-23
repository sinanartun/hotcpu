# HotCPU website · Amazon OneLink

The English guide lives at /#gear. Without settings it works as an editorial
guide. No account is created or activated by deploying this code.

1. Register the actual website domain in US Associates Central. Keep paid
   links on the website. Do not distribute Amazon links through the desktop app.
2. In [OneLink](https://affiliate-program.amazon.com/help/node/topic/G2L3ZBRGXTS7EMEY),
   enable eligible markets, link any required local accounts and map tracking
   IDs. Complete the applicable payment and tax settings.
3. Copy .env.example to .env.local for development. Set VITE_AMAZON_US_TAG
   to your US tracking ID ending in -20. Enter a reviewed US product's
   ten-character ASIN for each enabled category. Blank fields hide that link.
   All VITE_ values are public. Never put credentials or API keys here.
4. Run `node --test` and `npm run dev` from website. Check /#gear, including
   the disclosure and the tag on each link. Use OneLink's Check Matching
   Products to preview local destinations. Prefer exact matches for hardware.
   Leave the meter disabled unless plug, voltage and load ratings are suitable
   for the target markets. Do not order through your own links.
5. Set the same public variables in the website build environment and rebuild
   with `npm run build`. Verify the published links again. Remove a product's
   ASIN and rebuild to disable it. OneLink controls destination and attribution.
