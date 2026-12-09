var d=globalThis.d3||{}; console.log(d.mean([1,2,3,4]), d.quantile([1,2,3,4,5],0.5), JSON.stringify(d.bin()([1,2,3,4,5,6]).map(b=>b.length)), d.group?[...d.group([1,2,3,4],x=>x%2).keys()].join():'');
