// Only generate direct US product links. Never substitute a default affiliate.
export function amazonProductUrl(tag, asin) {
  if (!tag || !/^[a-z0-9][a-z0-9-]*-20$/i.test(tag)) return null;
  if (!asin || !/^[A-Z0-9]{10}$/.test(asin)) return null;
  return `https://www.amazon.com/dp/${asin}?tag=${tag}`;
}
