import test from 'node:test';
import assert from 'node:assert/strict';
import { amazonProductUrl } from '../src/amazon.js';

test('preserves the US tracking ID and product code in a direct Amazon link', () => {
  assert.equal(amazonProductUrl('demo-20', 'B000TEST01'),
    'https://www.amazon.com/dp/B000TEST01?tag=demo-20');
});

test('missing or malformed configuration produces no paid link', () => {
  for (const tag of [undefined, '', 'demo-21', 'other&tag=demo-20']) {
    assert.equal(amazonProductUrl(tag, 'B000TEST01'), null);
  }
  for (const asin of [undefined, '', 'SHORT', 'B000TEST01?tag=x']) {
    assert.equal(amazonProductUrl('demo-20', asin), null);
  }
});
