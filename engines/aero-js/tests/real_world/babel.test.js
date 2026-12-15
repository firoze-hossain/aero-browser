console.log(globalThis.Babel.transform('const f=(a)=>a**2; class A{x=1; #p=2}',{presets:['env']}).code.replace(/\s+/g,' ').slice(0,200));
