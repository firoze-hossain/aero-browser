// SITE: 11_bbc
// URL: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/02w2j6a0szhem.js
// ERROR: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/02w2j6a0szhem.js:1: SyntaxError (1:19): unterminated template expression
(globalThis.TURBOPACK||(globalThis.TURBOPACK=[])).push(["object"==typeof document?document.currentScript:void 0,81125,e=>{"use strict";let a={article:"content-types:dot",audio:"content-types:audio-new",brand:"content-types:audio-new",episode:"content-types:audio-new",link:"content-types:dot",live:"content-types:live",newsstream:"playback-avkx:stop",video:"playback-avkx:play"},t=["article","live","link"],s=Object.keys(a).filter(e=>!t.includes(e)).reduce((e,t)=>({...e,[t]:a[t]}),{});e.s(["ContentTypeIconMapper",0,a,"IndexCardLabelContentTypeIconMapper",0,s])},665624,e=>{"use strict";e.s(["isIncludedInArray",0,function(e,a){return a.includes(e)}],665624)},36254,74735,e=>{"use strict";var a=e.i(760814),t=e.i(665624),s=e.i(339228),r=e.i(222009);let l=["aberdeen","derby","ipswich","newport","st-albans","wrexham"],p=["dundee","edinburgh","lancaster","leeds","liverpool","milton","newcastle","northampton","southend"],i=["birmingham","glasgow","london","oxford","westminster","windsor"],o=["dundee","aberdeen"],n=["birmingham","edinburgh","glasgow","leeds","liverpool","london","oxford","westminster","westminster","windsor"];e.s(["iconWrapperId",0,"content-type-icon-wrapper","lDesktop",0,i,"labelId",0,"content-type-label","mDesktop",0,p,"mMobile",0,n,"sDesktop",0,l,"sMobile",0,o],74735);let d=["glasgow","birmingham","westminster"],c=a.default.div.withConfig({displayName:"IndexCardContentTypeLabel.styles__ContentTypeLabelStyled",componentId:"sc-a498a926-0"})`
  ${({$type:e,$hideOnMobile:l,$dark:p,theme:i})=>a.css`
    background-color: ${p?i.contentIndicator.large.onInverse.background.value:i.contentIndicator.large.normal.background.value};
    color: ${p?i.contentIndicator.large.onInverse.content.value:i.contentIndicator.large.normal.content.value};
    justify-content: center;
    justify-items: center;
    align-items: center;
    position: absolute;
    min-width: 24px;
    bottom: 0;
    display: grid;
    left: 0;
    ${(0,r.applyZIndex)("level2")};

    ${(0,s.applyStylesForBreakpoints)(a.css`
        left: ${(0,t.isIncludedInArray)(e,d)?"-16px":"0px"};
        display: ${l?"none":"grid"};
      `,"group2")}
  `}
`,y=a.default.div.withConfig({displayName:"IndexCardContentTypeLabel.styles__IconWrapper",componentId:"sc-a498a926-1"})`
  ${({$type:e})=>a.css`
    justify-content: center;
    align-items: center;
    display: flex;

    ${(0,t.isIncludedInArray)(e,l)&&a.css`
      height: 20px;
      width: 20px;
      margin: 2px;

      & > svg {
        height: 13px;
      }
    `}

    ${(0,t.isIncludedInArray)(e,p)&&a.css`
      height: 32px;
      width: 32px;
      margin: 4px;

      & > svg {
        height: 20px;
      }
    `}

    ${(0,t.isIncludedInArray)(e,i)&&a.css`
      height: 48px;
      width: 48px;
      margin: 8px;

      & > svg {
        height: 30px;
      }
    `}

    ${"southend"===e&&(0,s.applyStylesForBreakpoints)(a.css`
        height: 20px;
        width: 20px;
        margin: 4px;

        & > svg {
          height: 16px;
        }
      `,"group3")};

    ${(0,s.applyStylesForBreakpoints)(a.css`
        ${(0,t.isIncludedInArray)(e,o)&&a.css`
          height: 20px;
          width: 20px;
          margin: 2px;

          & > svg {
            height: 13px;
          }
        `}

        ${(0,t.isIncludedInArray)(e,n)&&a.css`
          height: 32px;
          width: 32px;
          margin: 4px;

          & > svg {
            height: 20px;
          }
        `}
      `,"group2")};
  `}
`;e.s(["ContentTypeLabelStyled",0,c,"IconWrapper",0,y],36254)},765919,752759,e=>{"use strict";e.s(["ContentTextMapper",0,{article:"",audio:"",link:"",live:"LIVE",video:""},"cardTypesWithIcon",0,["birmingham","cambridge","chester","dundee","edinburgh","glasgow","inverness","kingston","leeds","liverpool","london","londonderry","manchester","oxford","sheffield","windsor","westminster"],"cardTypesWithImages",0,["aberdeen","ashford","belfast","birmingham","brighton","derby","derry","dundee","edinburgh","glasgow","glastonbury","inverness","kingston","lancaster","leeds","liverpool","london","milton","newcastle","newport","northampton","oxford","sheffield","somerset","southend","st-albans","wakefield","windsor","westminster","wrexham"],"lDesktop",0,["london","windsor","oxford","glasgow","westminster"],"lMobile",0,["london","windsor","oxford","glasgow","westminster"],"mDesktop",0,["lancaster","liverpool","leeds","milton"],"mMobile",0,["lancaster","liverpool","leeds","milton"],"mediaContentTypes",0,["audio","video","brand","episode"],"sDesktop",0,["edinburgh","dundee","manchester","chester"],"sMobile",0,["edinburgh","dundee","manchester","chester"],"xlDesktop",0,["birmingham"],"xlMobile",0,["birmingham"],"xsDesktop",0,["cambridge","kingston"],"xsMobile",0,["cambridge","kingston"],"xxlDesktop",0,["sheffield"],"xxlMobile",0,["sheffield"]],765919),e.s(["cardsTypesWithFullWidth",0,["london","glasgow","oxford","birmingham","westminster","sheffield","windsor","nonPlayable"],"cardsWithExtraLargeTypo",0,["birmingham","sheffield"],"cardsWithExtraSmallTypo",0,["cambridge"],"cardsWithLargeTypo",0,["glasgow","london","oxford","westminster","windsor"],"cardsWithMediumTypo",0,["leeds","liverpool","newcastle","wrexham"],"cardsWithSmallTypo",0,["belfast","cardiff","chester","derby","derry","dundee","edinburgh","ipswich","manchester"],"londonGlasgow",0,["london","glasgow","westminster"]],752759)},803011,712787,e=>{"use strict";var a=e.i(391398),t=e.i(879677),s=e.i(665624),r=e.i(65739),l=e.i(81125),p=e.i(765919),i=e.i(760814),o=e.i(339228),n=e.i(570549),d=e.i(36254),c=e.i(752759);let y=i.default.div.withConfig({displayName:"IndexCardHeading.styles__TitleWrapperStyled",componentId:"sc-c7d910a6-0"})`
  ${({$type:e})=>i.css`
    width: 100%;
    margin-right: 0;

    ${"westminster"!==e&&i.css`
      ${(0,o.applyStylesForBreakpoints)(i.css`
          margin-right: 8px;
        `,"group2")};
    `}

    ${["birmingham","kingston"].includes(e)&&i.css`
      display: grid;
      row-gap: 8px;
      margin: 0;
      place-items: center;
    `}
  `}
`,g=i.default.div.withConfig({displayName:"IndexCardHeading.styles__TitleGravityWrapper",componentId:"sc-c7d910a6-1"})`
  ${({$cardType:e})=>i.css`
    ${!["liverpool","newcastle","kingston"].includes(e)&&i.css`
      ${(0,o.applyStylesForBreakpoints)(i.css`
          min-height: 32px;
          display: flex;
          align-items: center;
        `,"group2")};
      width: 100%;
    `}

    ${"birmingham"===e&&i.css`
      display: flex;
      justify-content: center;
      align-items: center;
      text-align: center;
      ${(0,o.applyStylesForBreakpoints)(i.css`
          min-height: 32px;
          display: flex;
        `,"group2")};
      width: 100%;
    `}

    ${"cambridge"===e&&i.css`
      &:hover {
        text-decoration: underline;
      }
    `}
  `}
`,u=e=>i.css`
  ${e?i.css`
        display: flex;
        flex-direction: row;
        justify-content: flex-start;
        float: none;
      `:i.css`
        float: left;
      `}
`,h=(0,i.default)(d.IconWrapper).withConfig({displayName:"IndexCardHeading.styles__InlineIconWrapper",componentId:"sc-c7d910a6-2"})`
  ${({$contentType:e,$type:a,theme:t,$isInverse:r,$firstTitleWordLength:l})=>i.css`
    color: ${t.text.default.value};
    grid-template-columns: auto auto;
    align-items: center;
    position: relative;
    padding-left: 2px;
    margin: 0 6px 0 0;
    display: grid;
    height: auto;
    width: auto;

    ${"westminster"===a?i.css`
          ${i.css`
  ${(0,o.applyStylesForBreakpoints)(i.css`
      ${u(l>30)};
    `,"group6")};

  ${(0,o.applyStylesForBreakpoints)(i.css`
      ${u(l>30)};
    `,"group5")};

  ${(0,o.applyStylesForBreakpoints)(i.css`
      ${u(l>30)};
    `,"group4")};

  ${(0,o.applyStylesForBreakpoints)(i.css`
      ${u(l>24)};
    `,"group3")};

  ${(0,o.applyStylesForBreakpoints)(i.css`
      ${u(l>16)};
    `,"group2")};
`}
        `:i.css`
          float: left;
        `}

    ${r&&i.css`
      color: ${t.text.onInverseBG.default.value};
    `}

    ${"live"===e&&i.css`
      color: ${t.live.default.value};
    `}


    ${(0,s.isIncludedInArray)(a,p.xsDesktop)&&i.css`
      gap: 1.6px;

      & > svg {
        height: 16.7px;
        width: 16.7px;
      }
    `}

    ${(0,s.isIncludedInArray)(a,p.sDesktop)&&i.css`
      gap: 1.8px;

      & > svg {
        height: 18.3px;
        width: 18.3px;
      }
    `}

    ${(0,s.isIncludedInArray)(a,p.mDesktop)&&i.css`
      gap: 2.3px;

      & > svg {
        height: 23px;
        width: 23px;
      }
    `}

    ${(0,s.isIncludedInArray)(a,p.lDesktop)&&i.css`
      gap: 2.6px;

      & > svg {
        height: 26.7px;
        width: 26.7px;
      }
    `}

    ${(0,s.isIncludedInArray)(a,p.xlDesktop)&&i.css`
      gap: 3px;

      & > svg {
        height: 30px;
        width: 30px;
      }
    `}

    ${(0,s.isIncludedInArray)(a,p.xxlDesktop)&&i.css`
      gap: 3.5px;

      & > svg {
        height: 35px;
        width: 35px;
      }
    `}

    ${(0,o.applyStylesForBreakpoints)(i.css`
        ${(0,s.isIncludedInArray)(a,p.xsMobile)&&i.css`
          gap: 1.6px;

          & > svg {
            height: 17px;
          }
        `}

        ${(0,s.isIncludedInArray)(a,p.sMobile)&&i.css`
          gap: 1.8px;

          & > svg {
            height: 18px;
          }
        `}

        ${(0,s.isIncludedInArray)(a,p.mMobile)&&i.css`
          gap: 2px;

          & > svg {
            height: 20px;
          }
        `}

        ${(0,s.isIncludedInArray)(a,p.lMobile)&&i.css`
          gap: 2.3px;

          & > svg {
            height: 23px;
          }
        `}

        ${(0,s.isIncludedInArray)(a,p.xlMobile)&&i.css`
          gap: 2.7px;

          & > svg {
            height: 27px;
          }
        `}

        ${(0,s.isIncludedInArray)(a,p.xxlMobile)&&i.css`
          gap: 3px;

          & > svg {
            height: 30px;
          }
        `}
      `,"group2")}
  `}
`,m=i.default.h2.withConfig({displayName:"IndexCardHeading.styles__CardHeadlineStyled",componentId:"sc-c7d910a6-3"})`
  ${({theme:e,$type:a,$isInverse:t})=>i.css`
    color: ${e.text.default.value};

    ${"leeds"===a&&i.css`
      margin-bottom: 4px;
      ${(0,o.applyStylesForBreakpoints)(i.css`
          margin-bottom: 0;
        `,"group2")};
    `}

    ${(0,s.isIncludedInArray)(a,c.cardsTypesWithFullWidth)&&i.css`
      ${(0,n.applyTypography)(e.promoHeadline.large.default.bpLarge)};
      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.promoHeadline.large.default.bpSmall)};
        `,"group2")};
    `}

    ${t&&i.css`
      color: ${e.text.onInverseBG.default.value};
    `}

    ${(0,s.isIncludedInArray)(a,c.cardsWithExtraSmallTypo)&&i.css`
      ${(0,n.applyTypography)(e.promoHeadline.xSmall.default.bpLarge)};

      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.promoHeadline.xSmall.default.bpSmall)};
        `,"group2")};
    `}


    ${(0,s.isIncludedInArray)(a,c.cardsWithSmallTypo)&&i.css`
      ${(0,n.applyTypography)(e.promoHeadline.small.default.bpLarge)};
      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.promoHeadline.small.default.bpSmall)};
        `,"group2")};
    `}


    ${(0,s.isIncludedInArray)(a,c.cardsWithMediumTypo)&&i.css`
      ${(0,n.applyTypography)(e.promoHeadline.medium.default.bpLarge)};

      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.promoHeadline.medium.default.bpSmall)};
        `,"group2")};
    `}

    ${(0,s.isIncludedInArray)(a,c.cardsWithLargeTypo)&&i.css`
      ${(0,n.applyTypography)(e.promoHeadline.large.default.bpLarge)};

      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.promoHeadline.large.default.bpSmall)};
        `,"group2")};
    `}


    ${(0,s.isIncludedInArray)(a,c.cardsWithExtraLargeTypo)&&i.css`
      ${(0,n.applyTypography)(e.promoHeadline.extraLargelight.default.bpLarge)};

      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.promoHeadline.extraLargelight.default.bpSmall)};
        `,"group2")};
    `}

    ${("liverpool"===a||"newcastle"===a)&&i.css`
      margin-bottom: 12px;
      ${(0,n.applyTypography)(e.promoHeadline.medium.default.bpLarge)};
      ${(0,o.applyStylesForBreakpoints)(i.css`
          margin-bottom: 8px;
          ${(0,n.applyTypography)(e.promoHeadline.small.default.bpSmall)};
        `,"group2")};
    `}

    ${"sheffield"===a&&i.css`
      ${(0,n.applyTypography)(e.promoHeadline.extraLarge.default.bpLarge)};

      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.promoHeadline.veryLarge.default.bpLarge)};
        `,"group4")};

      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.promoHeadline.extraLarge.default.bpSmall)};
        `,"group2")};
    `}

    ${"kingston"===a&&i.css`
      text-align: center;
      max-width: 930px;
      ${(0,n.applyTypography)(e.maxMode.headline.extraLarge.default.bpLarge)};

      ${(0,o.applyStylesForBreakpoints)(i.css`
          max-width: 894px;
        `,"group5")}

      ${(0,o.applyStylesForBreakpoints)(i.css`
          max-width: unset;
        `,"group4")};

      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.maxMode.headline.large.default.bpLarge)};
        `,"group3")};

      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.maxMode.headline.extraLarge.default.bpSmall)};
        `,"group2")};
    `};

    ${"newport"===a&&i.css`
      ${(0,n.applyTypography)(e.promoHeadline.large.default.bpLarge)};

      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.promoHeadline.small.default.bpSmall)};
        `,"group2")};
    `};

    ${"st-albans"===a&&i.css`
      ${(0,n.applyTypography)(e.promoHeadline.small.default.bpLarge)};

      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.promoHeadline.xSmall.default.bpLarge)};
        `,"group5")};

      ${(0,o.applyStylesForBreakpoints)(i.css`
          ${(0,n.applyTypography)(e.promoHeadline.xSmall.default.bpSmall)};
        `,"group2")};
    `};

    ${"westminster"===a&&i.css`
      overflow-wrap: anywhere;
    `}
  `};
`,x=i.default.span.withConfig({displayName:"IndexCardHeading.styles__ContentTypeLabelStyled",componentId:"sc-c7d910a6-4"})`
  ${({theme:e,$isLive:a,$type:t,$isInverse:r})=>i.css`
    color: ${e.text.default.value};
    ${(0,s.isIncludedInArray)(t,p.xsDesktop)&&(0,n.applyTypography)(e.kicker.indexcardHeadlinexSmall.bpLarge)}
    ${(0,s.isIncludedInArray)(t,p.sDesktop)&&(0,n.applyTypography)(e.kicker.indexcardHeadlineSmall.bpLarge)}
    ${(0,s.isIncludedInArray)(t,p.mDesktop)&&(0,n.applyTypography)(e.kicker.indexcardHeadlineMedium.bpLarge)}
    ${(0,s.isIncludedInArray)(t,p.lDesktop)&&(0,n.applyTypography)(e.kicker.indexcardHeadlineLarge.bpLarge)}
    ${(0,s.isIncludedInArray)(t,p.xlDesktop)&&(0,n.applyTypography)(e.kicker.indexcardHeadlineVeryLarge.bpLarge)}
    ${(0,s.isIncludedInArray)(t,p.xxlDesktop)&&(0,n.applyTypography)(e.kicker.indexcardHeadlineExtraLarge.bpLarge)}
    ${(0,o.applyStylesForBreakpoints)(i.css`
        ${(0,s.isIncludedInArray)(t,p.xsDesktop)&&(0,n.applyTypography)(e.kicker.indexcardHeadlinexSmall.bpSmall)}
        ${(0,s.isIncludedInArray)(t,p.sDesktop)&&(0,n.applyTypography)(e.kicker.indexcardHeadlineSmall.bpSmall)}
        ${(0,s.isIncludedInArray)(t,p.mDesktop)&&(0,n.applyTypography)(e.kicker.indexcardHeadlineMedium.bpSmall)}
        ${(0,s.isIncludedInArray)(t,p.lDesktop)&&(0,n.applyTypography)(e.kicker.indexcardHeadlineLarge.bpSmall)}
        ${(0,s.isIncludedInArray)(t,p.xlDesktop)&&(0,n.applyTypography)(e.kicker.indexcardHeadlineVeryLarge.bpSmall)}
        ${(0,s.isIncludedInArray)(t,p.xxlDesktop)&&(0,n.applyTypography)(e.kicker.indexcardHeadlineExtraLarge.bpSmall)}
      `,"group2")};
    ${r&&i.css`
      color: ${e.text.onInverseBG.default.value};
    `}
    ${a&&i.css`
      color: ${e.live.default.value};
    `};
    text-decoration: none !important;
    text-transform: uppercase;
  `}
`,$=i.default.div.withConfig({displayName:"IndexCardHeading.styles__ExternalLinkIconStyled",componentId:"sc-c7d910a6-5"})`
  display: inline-flex;
  margin-left: 5px;
`;e.s(["CardHeadlineStyled",0,m,"ContentTypeLabelStyled",0,x,"ExternalLinkIconStyled",0,$,"InlineIconWrapper",0,h,"TitleGravityWrapper",0,g,"TitleWrapperStyled",0,y],712787),e.s(["default",0,({isInverse:e,contentType:i,type:o,title:n,isLiveNow:d,isLinkExternal:c=!1})=>{let u=d?"live":i,I=d&&(0,s.isIncludedInArray)(o,p.cardTypesWithIcon),f=p.mediaContentTypes.includes(u)&&!(0,s.isIncludedInArray)(o,p.cardTypesWithImages),b=l.ContentTypeIconMapper[u],[{length:v}]=(0,t.default)(n.split(" "),"");return(0,a.jsx)(g,{$cardType:o,children:(0,a.jsxs)(y,{$type:o,children:[(I||f)&&(0,a.jsxs)(h,{$isInverse:e,$contentType:u,$type:o,$firstTitleWordLength:v,children:[b&&(0,a.jsx)(r.default,{"data-testid":"inline-icon",name:b}),"video"!==i&&(0,a.jsx)(x,{$isLive:"live"===u,$isInverse:e,$type:o,children:p.ContentTextMapper[u]})]}),(0,a.jsxs)(m,{$isInverse:e,"data-testid":"card-headline",$type:o,children:[n,c&&(0,a.jsx)($,{children:(0,a.jsx)(r.default,{"data-testid":"external-link-icon",name:"actions:external-link",height:16,width:16})})]})]})})}],803011)},130388,e=>{"use strict";var a=e.i(391398),t=e.i(65739),s=e.i(81125),r=e.i(74735),l=e.i(36254);e.s(["default",0,({hideOnMobile:e,contentType:p,hideIcon:i,type:o,dark:n,height:d=30,width:c=30})=>{let y=s.IndexCardLabelContentTypeIconMapper[p];return y?(0,a.jsx)(l.ContentTypeLabelStyled,{$hideOnMobile:e,"data-testid":r.labelId,$type:o,$dark:n,children:!i&&(0,a.jsx)(l.IconWrapper,{"data-testid":r.iconWrapperId,$type:o,children:(0,a.jsx)(t.default,{type:y,name:y,height:d,width:c})})}):null}])},376833,e=>{"use strict";var a=e.i(391398),t=e.i(84541),s=e.i(868783),r=e.i(303854),l=e.i(760814),p=e.i(339228),i=e.i(570549);let o=e=>{switch(e){case"oxford":case"liverpool":case"leeds":return["2px","0px"];default:return["0px","0px"]}},n=l.default.div.withConfig({displayName:"IndexCardMetadata.styles__MetadataStyled",componentId:"sc-10966952-0"})`
  ${({$type:e,$layout:a})=>l.css`
    margin-top: ${o(e)[1]};
    height: ${"bottom"===a?"32px":"auto"};
    align-items: center;
    display: flex;
    gap: 8px;
    ${"liverpool"===e&&"bottom"===a&&l.css`
      position: absolute;
      bottom: 0;
    `}
    ${("liverpool"===e||"leeds"===e)&&"left"===a&&l.css`
      ${(0,p.applyStylesForBreakpoints)(l.css`
          display: none;
        `,"group1","group2")}
    `}
    ${(0,p.applyStylesForBreakpoints)(l.css`
        margin-top: ${o(e)[0]};
      `,"group1","group2")}
    ${"leeds"===e&&l.css`
      margin-top: ${o(e)[2]};
      margin-bottom: 12px;
      ${(0,p.applyStylesForBreakpoints)(l.css`
          margin-top: ${o(e)[2]};
          margin-bottom: 8px;
        `,"group1","group2")}
    `}

    ${"aberdeen"===e&&l.css`
      flex-wrap: wrap;
      display: flex;
      height: auto;
    `}
  `}
`,d=l.default.span.withConfig({displayName:"IndexCardMetadata.styles__MetaDataDateStyled",componentId:"sc-10966952-1"})`
  ${({theme:e,$isInverse:a,$layout:t,$type:s})=>l.css`
    ${(0,i.applyTypography)(e.metaData.regular)};
    color: ${a?e.text.onInverseBG.lowEmpasis.value:e.text.lowEmphasis.value};
    ${("liverpool"===s||"leeds"===s)&&l.css`
      ${(0,p.applyStylesForBreakpoints)(l.css`
          display: ${"left"===t?"block":"none"};
        `,"group3","group4","group5","group6")};
      ${(0,p.applyStylesForBreakpoints)(l.css`
          display: ${"bottom"===t?"block":"none"};
        `,"group1","group2")};
    `};
  `};
`,c=l.default.span.withConfig({displayName:"IndexCardMetadata.styles__MetaDataTagStyled",componentId:"sc-10966952-2"})`
  ${({theme:e,$isInverse:a})=>l.css`
    color: ${a?e.text.onInverseBG.lowEmpasis.value:e.text.lowEmphasis.value};
    ${(0,i.applyTypography)(e.metaData.regular)};
    pointer-events: none;
  `};
`,y=l.default.div.withConfig({displayName:"IndexCardMetadata.styles__Separator",componentId:"sc-10966952-3"})`
  ${({theme:e,$type:a,$isInverse:t})=>l.css`
    background-color: ${t?e.nonInteractive.onInverseBG.lowEmphasis.value:e.nonInteractive.onDefaultBG.lowEmphasis.value};
    margin: auto 2px;
    height: 16px;
    width: 1px;
    ${("liverpool"===a||"leeds"===a)&&l.css`
      ${(0,p.applyStylesForBreakpoints)(l.css`
          display: none;
        `,"group3","group4","group5","group6")};
      ${(0,p.applyStylesForBreakpoints)(l.css`
          display: block;
        `,"group1","group2")};
    `};
  `}
`,g=({contentType:e,lastUpdated:t,formatType:s,cardType:l,isInverse:p,layout:i})=>t&&"live"!==e&&"newcastle"!==l&&"seo-archive"!==s?(0,a.jsx)(d,{suppressHydrationWarning:!0,"data-testid":"card-metadata-lastupdated",$isInverse:p,$layout:i,$type:l,children:(0,r.formatTimestamp)(t,s)}):null,u=(0,s.withCMSFallback)(({lastUpdated:e,contentType:s,isInverse:r,comments:l,cardType:p="oxford",topics:i=[],layout:o="bottom",formatType:d,isLiveNow:u=!1})=>{let h=i.find(e=>"news"!==e),m=!u&&"live"!==s&&!!e,x=["radio"].includes(s)||"seo-archive"===d,$=!["newport","liverpool"].includes(p);return x?null:(0,a.jsxs)(n,{$type:p,$layout:o,children:[m&&(0,a.jsx)(g,{lastUpdated:e,formatType:d,isInverse:r,cardType:p,layout:o}),$&&!!i.length&&e&&"bottom"===o&&"live"!==s&&"newcastle"!==p&&(0,a.jsx)(y,{$type:p,"data-testid":"card-metadata-separator",$isInverse:r}),$&&!!i.length&&"bottom"===o&&!!h&&(0,a.jsx)(c,{"data-testid":"card-metadata-tag",$isInverse:r,children:h}),l&&"bottom"===o&&(0,a.jsx)(t.default,{icon:"participate:comments",text:l.toString(),iconPosition:"right",type:"unboxed"})]})},({lastUpdated:e,contentType:s,isInverse:r,comments:l,cardType:p="oxford",topics:i=[],layout:o="bottom",formatType:d})=>{let u=i.find(e=>"news"!==e),h=!["newport","liverpool"].includes(p);return(0,a.jsxs)(n,{$type:p,$layout:o,children:[(0,a.jsx)(g,{lastUpdated:e,formatType:d,isInverse:r,cardType:p,layout:o,contentType:s}),h&&!!i.length&&e&&"bottom"===o&&"live"!==s&&(0,a.jsx)(y,{$type:p,"data-testid":"card-metadata-separator",$isInverse:r}),h&&!!i.length&&"bottom"===o&&!!u&&(0,a.jsx)(c,{"data-testid":"card-metadata-tag",$isInverse:r,children:u}),l&&"bottom"===o&&(0,a.jsx)(t.default,{icon:"participate:comments",text:l.toString(),iconPosition:"right",type:"unboxed"})]})});e.s(["default",0,u],376833)},15726,e=>{"use strict";var a=e.i(391398),t=e.i(893409),s=e.i(179286),r=e.i(130388),l=e.i(803011),p=e.i(376833);let i="edinburgh";var o=e.i(760814),n=e.i(339228),d=e.i(570549);let c=o.default.div.withConfig({displayName:"Edinburgh.styles__CardStyled",componentId:"sc-73f6adba-0"})`
  ${({theme:e,$hideBottomBorder:a})=>o.css`
    grid-auto-rows: auto auto 1fr auto;
    position: relative;
    display: grid;
    padding-bottom: ${a?0:"16px"};

    ${!a&&o.css`
      border-bottom: 1px solid ${e.divider.lowEmphasis.value};
    `};

    &:hover {
      img {
        opacity: 0.8;
      }

      h2 {
        text-decoration: underline;
      }
    }
  `}
`,y=o.default.div.withConfig({displayName:"Edinburgh.styles__MediaWrapperStyled",componentId:"sc-73f6adba-1"})`
  position: relative;
`,g=o.default.div.withConfig({displayName:"Edinburgh.styles__MediaStyled",componentId:"sc-73f6adba-2"})`
  height: 100%;
  width: 100%;

  img {
    aspect-ratio: 16 / 9;
    object-fit: cover;
  }
`,u=o.default.div.withConfig({displayName:"Edinburgh.styles__TextWrapperStyled",componentId:"sc-73f6adba-3"})`
  ${({$isInverse:e,theme:a})=>o.css`
    background-color: ${e?a.container.onInverseBG2.value:a.interactiveInnner.onInverseBG.value};
    color: ${e?a.interactiveInnner.onDefaultBG.value:a.interactiveInnner.onInverseBG.value};
    gap: 12px;
    display: grid;
    padding-top: 12px;
  `}
`,h=o.default.p.withConfig({displayName:"Edinburgh.styles__DescriptionStyled",componentId:"sc-73f6adba-4"})`
  ${({theme:e,$isInverse:a})=>o.css`
    color: ${a?e.text.onInverseBG.default.value:e.text.default.value};

    ${(0,d.applyTypography)(e.promoDescription.regular.bpLarge)};

    ${(0,n.applyStylesForBreakpoints)(o.css`
        ${(0,d.applyTypography)(e.promoDescription.regular.bpSmall)};
      `,"group2")}
  `}
`;e.s(["default",0,({description:e,metadata:o,hideMetadata:n,hideDescription:d,testId:m="",title:x,image:$,href:I,isInverse:f,hideBottomBorder:b,isLiveNow:v,collectionAnalytics:k,linkType:w})=>{let{contentType:T="article"}=o,S=k?`${i}:${k}`:i;return(0,a.jsx)(t.default,{href:I,linkType:w,children:(0,a.jsxs)(c,{"data-testid":`${m}${i}-${T}`,$hideBottomBorder:b,children:[$&&(0,a.jsxs)(y,{"data-testid":"card-media-wrapper",children:[(0,a.jsx)(g,{"data-testid":"card-media",children:(0,a.jsx)(s.default,{...$,cardType:S,isInverse:f})}),(0,a.jsx)(r.default,{contentType:T,dark:f,type:i})]}),(0,a.jsxs)(u,{"data-testid":"card-text-wrapper",$isInverse:f,children:[x&&(0,a.jsx)(l.default,{contentType:T,isInverse:f,title:x,type:i,isLiveNow:v}),!d&&e&&(0,a.jsx)(h,{"data-testid":"card-description",$isInverse:f,children:e}),!n&&o&&(0,a.jsx)(p.default,{isInverse:f,...o,cardType:i,layout:"bottom",href:I})]})]})})}],15726)},46385,e=>{e.n(e.i(15726))}]);