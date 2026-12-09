var I=globalThis.Immutable; var m=I.Map({a:1,b:I.List([1,2])}); console.log(JSON.stringify(m.setIn(['b',0],9).toJS()), I.Range(0,5).map(x=>x*x).toArray().join());
