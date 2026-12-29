// SITE: 11_bbc
// URL: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/004vauwu48azs.js
// ERROR: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/004vauwu48azs.js:1: SyntaxError (1:19): unterminated template expression
(globalThis.TURBOPACK||(globalThis.TURBOPACK=[])).push(["object"==typeof document?document.currentScript:void 0,81125,e=>{"use strict";let t={article:"content-types:dot",audio:"content-types:audio-new",brand:"content-types:audio-new",episode:"content-types:audio-new",link:"content-types:dot",live:"content-types:live",newsstream:"playback-avkx:stop",video:"playback-avkx:play"},i=["article","live","link"],n=Object.keys(t).filter(e=>!i.includes(e)).reduce((e,i)=>({...e,[i]:t[i]}),{});e.s(["ContentTypeIconMapper",0,t,"IndexCardLabelContentTypeIconMapper",0,n])},665624,e=>{"use strict";e.s(["isIncludedInArray",0,function(e,t){return t.includes(e)}],665624)},36254,74735,e=>{"use strict";var t=e.i(760814),i=e.i(665624),n=e.i(339228),s=e.i(222009);let a=["aberdeen","derby","ipswich","newport","st-albans","wrexham"],o=["dundee","edinburgh","lancaster","leeds","liverpool","milton","newcastle","northampton","southend"],l=["birmingham","glasgow","london","oxford","westminster","windsor"],p=["dundee","aberdeen"],r=["birmingham","edinburgh","glasgow","leeds","liverpool","london","oxford","westminster","westminster","windsor"];e.s(["iconWrapperId",0,"content-type-icon-wrapper","lDesktop",0,l,"labelId",0,"content-type-label","mDesktop",0,o,"mMobile",0,r,"sDesktop",0,a,"sMobile",0,p],74735);let d=["glasgow","birmingham","westminster"],c=t.default.div.withConfig({displayName:"IndexCardContentTypeLabel.styles__ContentTypeLabelStyled",componentId:"sc-a498a926-0"})`
  ${({$type:e,$hideOnMobile:a,$dark:o,theme:l})=>t.css`
    background-color: ${o?l.contentIndicator.large.onInverse.background.value:l.contentIndicator.large.normal.background.value};
    color: ${o?l.contentIndicator.large.onInverse.content.value:l.contentIndicator.large.normal.content.value};
    justify-content: center;
    justify-items: center;
    align-items: center;
    position: absolute;
    min-width: 24px;
    bottom: 0;
    display: grid;
    left: 0;
    ${(0,s.applyZIndex)("level2")};

    ${(0,n.applyStylesForBreakpoints)(t.css`
        left: ${(0,i.isIncludedInArray)(e,d)?"-16px":"0px"};
        display: ${a?"none":"grid"};
      `,"group2")}
  `}
`,h=t.default.div.withConfig({displayName:"IndexCardContentTypeLabel.styles__IconWrapper",componentId:"sc-a498a926-1"})`
  ${({$type:e})=>t.css`
    justify-content: center;
    align-items: center;
    display: flex;

    ${(0,i.isIncludedInArray)(e,a)&&t.css`
      height: 20px;
      width: 20px;
      margin: 2px;

      & > svg {
        height: 13px;
      }
    `}

    ${(0,i.isIncludedInArray)(e,o)&&t.css`
      height: 32px;
      width: 32px;
      margin: 4px;

      & > svg {
        height: 20px;
      }
    `}

    ${(0,i.isIncludedInArray)(e,l)&&t.css`
      height: 48px;
      width: 48px;
      margin: 8px;

      & > svg {
        height: 30px;
      }
    `}

    ${"southend"===e&&(0,n.applyStylesForBreakpoints)(t.css`
        height: 20px;
        width: 20px;
        margin: 4px;

        & > svg {
          height: 16px;
        }
      `,"group3")};

    ${(0,n.applyStylesForBreakpoints)(t.css`
        ${(0,i.isIncludedInArray)(e,p)&&t.css`
          height: 20px;
          width: 20px;
          margin: 2px;

          & > svg {
            height: 13px;
          }
        `}

        ${(0,i.isIncludedInArray)(e,r)&&t.css`
          height: 32px;
          width: 32px;
          margin: 4px;

          & > svg {
            height: 20px;
          }
        `}
      `,"group2")};
  `}
`;e.s(["ContentTypeLabelStyled",0,c,"IconWrapper",0,h],36254)},130388,e=>{"use strict";var t=e.i(391398),i=e.i(65739),n=e.i(81125),s=e.i(74735),a=e.i(36254);e.s(["default",0,({hideOnMobile:e,contentType:o,hideIcon:l,type:p,dark:r,height:d=30,width:c=30})=>{let h=n.IndexCardLabelContentTypeIconMapper[o];return h?(0,t.jsx)(a.ContentTypeLabelStyled,{$hideOnMobile:e,"data-testid":s.labelId,$type:p,$dark:r,children:!l&&(0,t.jsx)(a.IconWrapper,{"data-testid":s.iconWrapperId,$type:p,children:(0,t.jsx)(i.default,{type:h,name:h,height:d,width:c})})}):null}])},56529,e=>{"use strict";var t=e.i(391398),i=e.i(184919),n=e.i(893409),s=e.i(459949),a=e.i(868783),o=e.i(179286),l=e.i(130388);let p="ipswich";var r=e.i(760814),d=e.i(339228),c=e.i(570549),h=e.i(567290);let y=r.default.div.withConfig({displayName:"Ipswich.styles__ImageContainerStyled",componentId:"sc-9e107448-0"})`
  margin-bottom: 8px;
  position: relative;
`,g=r.default.h2.withConfig({displayName:"Ipswich.styles__BrandNameStyled",componentId:"sc-9e107448-1"})`
  ${({theme:e})=>r.css`
    ${(0,c.applyTypography)(e.promoSubheading.xSmall.default.bpLarge)};
    margin-bottom: 4px;
    color: #545658;

    ${(0,d.applyStylesForBreakpoints)(r.css`
        ${(0,c.applyTypography)(e.promoSubheading.xSmall.default.bpSmall)};
      `,"group2")};
  `}
`,u=r.default.h3.withConfig({displayName:"Ipswich.styles__EpisodeNameStyled",componentId:"sc-9e107448-2"})`
  ${({theme:e})=>r.css`
    ${(0,c.applyTypography)(e.promoHeadline.xxSmall.default.bpLarge)};

    ${(0,d.applyStylesForBreakpoints)(r.css`
        ${(0,c.applyTypography)(e.promoHeadline.xxSmall.default.bpSmall)};
      `,"group2")}
  `}
`,x=r.default.div.withConfig({displayName:"Ipswich.styles__SaveRowWrapper",componentId:"sc-9e107448-3"})`
  display: flex;
  flex-direction: row;
  gap: 6px;
  align-items: center;
  margin-top: auto;

  button {
    min-width: 24px;
    margin-right: 6px;

    svg {
      height: 12px;
    }
  }
`,m=r.default.div.withConfig({displayName:"Ipswich.styles__IpswichCardStyled",componentId:"sc-9e107448-4"})`
  width: 180px;
  display: flex;
  flex-direction: column;
  gap: 8px;
  height: 100%;

  img {
    aspect-ratio: 1/1;
    object-fit: cover;
  }

  ${h.RoundButton} {
    justify-content: flex-start;
    align-items: center;
    gap: 6px;

    span:first-of-type {
      width: 24px;
      height: 24px;
    }

    span:last-of-type {
      display: flex;
      align-items: center;
    }
  }

  a {
    &:hover {
      ${u} {
        text-decoration: underline;
      }
    }
  }

  ${(0,d.applyStylesForBreakpoints)(r.css`
      width: 145px;
    `,"group2")}
`,I=(0,a.withCMSFallback)(({testId:e="ipswich-card",href:a,image:r,collectionAnalytics:d,isInverse:c,brandName:h,seriesName:I,title:f,id:b,metadata:{duration:w=0,progress:v=0},avProperties:$,linkType:S})=>{let j=d?`${p}:${d}`:p;return(0,t.jsxs)(m,{"data-testid":e,children:[(0,t.jsxs)(n.default,{href:a,ariaLabel:`Audio: ${h||I} - ${f}`,linkType:S,children:[r&&(0,t.jsxs)(y,{children:[(0,t.jsx)(o.default,{...r,cardType:j,isInverse:c}),(0,t.jsx)(l.default,{contentType:"episode",type:p})]}),(0,t.jsx)(g,{children:h||I}),(0,t.jsx)(u,{children:f})]}),(0,t.jsxs)(x,{children:[(0,t.jsx)(s.SaveButton,{variant:"audio",alignment:"top-left",action:"save",isInverse:!1,iconPosition:"left",size:"small",testId:"ipswich-save-button",ariaLabel:"Save",contentSubtype:i.ContentSubtype.Episode,contentId:b,contentUrl:a,avProperties:$}),(0,t.jsx)(s.MediaProgress,{testId:"ipswich-progressbar",progressInSeconds:v,durationInSeconds:w,disableTimeLeft:v>0})]})]})},({testId:e="ipswich-card",href:i,image:s,collectionAnalytics:a,isInverse:r,brandName:d,metadata:c,title:h})=>{let{contentType:I="article"}=c,f=a?`${p}:${a}`:p;return(0,t.jsxs)(m,{"data-testid":`${e}${p}-${I}`,children:[(0,t.jsxs)(n.default,{href:i,children:[s&&(0,t.jsxs)(y,{children:[(0,t.jsx)(o.default,{...s,cardType:f,isInverse:r}),(0,t.jsx)(l.default,{contentType:"episode",type:p})]}),(0,t.jsx)(g,{children:d}),(0,t.jsx)(u,{children:h})]}),(0,t.jsx)(x,{})]})});e.s(["default",0,I],56529)},398144,e=>{e.n(e.i(56529))}]);