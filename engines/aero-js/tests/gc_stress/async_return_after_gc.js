class R{constructor(){this.status=200;this.bytes=new Uint8Array(300);this.headers={get(k){return 'abc'}}}}
async function fetch2(){let junk=[];for(let j=0;j<2000;j++)junk.push({a:j,s:'x'+j});let s='';for(let j=0;j<300;j++)s+=String.fromCharCode(j&255);return new R()}
(async()=>{
let bad=0;
for(let i=0;i<300;i++){
 const h=async()=>{const r=await fetch2();const x=r.headers.get('x-test');return [r.status,x]};
 const v=await h();
 if(!Array.isArray(v)){bad++; if(bad<4)print('BAD at '+i+' '+Object.keys(v))}
}
print('bad='+bad);
})();
