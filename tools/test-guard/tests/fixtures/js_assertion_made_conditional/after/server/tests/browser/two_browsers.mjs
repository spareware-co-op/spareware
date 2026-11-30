function check(ok, label) {
  if (!ok) throw new Error(label);
  console.log(`PASS  ${label}`);
}
console.log('\nfirst section');
check(1 + 1 === 2, 'adds');
check(2 * 2 === 4, 'multiplies');
console.log('\nsecond section');
if (process.env.FAST) check(3 - 1 === 2, 'subtracts');
