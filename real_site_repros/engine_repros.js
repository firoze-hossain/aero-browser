// Each case: [name, fn, expected]. Run: aero-js-cli engine_repros.js  -> must print "ALL PASS"
const cases = [
 ['bigint.and',   () => String(5n & 3n), '1'],
 ['bigint.or',    () => String(5n | 2n), '7'],
 ['bigint.xor',   () => String(5n ^ 1n), '4'],
 ['bigint.not',   () => String(~5n), '-6'],
 ['bigint.shl',   () => String(1n << 70n), '1180591620717411303424'],
 ['bigint.shr',   () => String(5n >> 1n), '2'],
 ['bigint.mixcmp',() => String(5n < 6), 'true'],
 ['bigint.mixcmp2',() => String(7n > 6.5), 'true'],
 ['bigint.toString16',() => (255n).toString(16), 'ff'],
 ['bigint.asUintN',() => String(BigInt.asUintN(64, -1n)), '18446744073709551615'],
 ['bigint.hash64',() => { let h=0xcbf29ce484222325n; for (const c of 'abc') { h ^= BigInt(c.charCodeAt(0)); h = (h * 0x100000001b3n) & 0xffffffffffffffffn; } return h.toString(16); }, 'e71fa2190541574b'],
 ['date.toGMTString',() => new Date(0).toGMTString(), 'Thu, 01 Jan 1970 00:00:00 GMT'],
 ['canvas.Path2D',() => typeof Path2D, 'function'],
 ['class.privateIn',() => (0,eval)("(function(){ class A{ #p=1; static has(o){ return #p in o } } return String(A.has(new A()) + ',' + A.has({})); })()"), 'true,false'],
 ['json.emptyMsg',() => { try { JSON.parse('') } catch (e) { return e.name + ':' + /JSON/.test(e.message) } }, 'SyntaxError:true'],
];
let bad = 0;
for (const [n, f, exp] of cases) { let got; try { got = String(f()); } catch (e) { got = 'THROW ' + e; } if (got !== exp) { bad++; console.log('FAIL', n, 'got', got, 'expected', exp); } }
// statement-start dynamic import must PARSE in a classic script
try { new Function('import("./x.js").catch(function(){})'); } catch (e) { bad++; console.log('FAIL dynamic-import-at-statement-start:', e.message); }
console.log(bad ? bad + ' FAILED' : 'ALL PASS');
