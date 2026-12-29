// SITE: 11_bbc
// URL: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/0d9awe5d081.2.js
// ERROR: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/0d9awe5d081.2.js:1: SyntaxError (1:19): unterminated template expression
(globalThis.TURBOPACK||(globalThis.TURBOPACK=[])).push(["object"==typeof document?document.currentScript:void 0,81125,e=>{"use strict";let t={article:"content-types:dot",audio:"content-types:audio-new",brand:"content-types:audio-new",episode:"content-types:audio-new",link:"content-types:dot",live:"content-types:live",newsstream:"playback-avkx:stop",video:"playback-avkx:play"},a=["article","live","link"],s=Object.keys(t).filter(e=>!a.includes(e)).reduce((e,a)=>({...e,[a]:t[a]}),{});e.s(["ContentTypeIconMapper",0,t,"IndexCardLabelContentTypeIconMapper",0,s])},665624,e=>{"use strict";e.s(["isIncludedInArray",0,function(e,t){return t.includes(e)}],665624)},36254,74735,e=>{"use strict";var t=e.i(760814),a=e.i(665624),s=e.i(339228),i=e.i(222009);let r=["aberdeen","derby","ipswich","newport","st-albans","wrexham"],l=["dundee","edinburgh","lancaster","leeds","liverpool","milton","newcastle","northampton","southend"],p=["birmingham","glasgow","london","oxford","westminster","windsor"],n=["dundee","aberdeen"],o=["birmingham","edinburgh","glasgow","leeds","liverpool","london","oxford","westminster","westminster","windsor"];e.s(["iconWrapperId",0,"content-type-icon-wrapper","lDesktop",0,p,"labelId",0,"content-type-label","mDesktop",0,l,"mMobile",0,o,"sDesktop",0,r,"sMobile",0,n],74735);let d=["glasgow","birmingham","westminster"],c=t.default.div.withConfig({displayName:"IndexCardContentTypeLabel.styles__ContentTypeLabelStyled",componentId:"sc-a498a926-0"})`
  ${({$type:e,$hideOnMobile:r,$dark:l,theme:p})=>t.css`
    background-color: ${l?p.contentIndicator.large.onInverse.background.value:p.contentIndicator.large.normal.background.value};
    color: ${l?p.contentIndicator.large.onInverse.content.value:p.contentIndicator.large.normal.content.value};
    justify-content: center;
    justify-items: center;
    align-items: center;
    position: absolute;
    min-width: 24px;
    bottom: 0;
    display: grid;
    left: 0;
    ${(0,i.applyZIndex)("level2")};

    ${(0,s.applyStylesForBreakpoints)(t.css`
        left: ${(0,a.isIncludedInArray)(e,d)?"-16px":"0px"};
        display: ${r?"none":"grid"};
      `,"group2")}
  `}
`,y=t.default.div.withConfig({displayName:"IndexCardContentTypeLabel.styles__IconWrapper",componentId:"sc-a498a926-1"})`
  ${({$type:e})=>t.css`
    justify-content: center;
    align-items: center;
    display: flex;

    ${(0,a.isIncludedInArray)(e,r)&&t.css`
      height: 20px;
      width: 20px;
      margin: 2px;

      & > svg {
        height: 13px;
      }
    `}

    ${(0,a.isIncludedInArray)(e,l)&&t.css`
      height: 32px;
      width: 32px;
      margin: 4px;

      & > svg {
        height: 20px;
      }
    `}

    ${(0,a.isIncludedInArray)(e,p)&&t.css`
      height: 48px;
      width: 48px;
      margin: 8px;

      & > svg {
        height: 30px;
      }
    `}

    ${"southend"===e&&(0,s.applyStylesForBreakpoints)(t.css`
        height: 20px;
        width: 20px;
        margin: 4px;

        & > svg {
          height: 16px;
        }
      `,"group3")};

    ${(0,s.applyStylesForBreakpoints)(t.css`
        ${(0,a.isIncludedInArray)(e,n)&&t.css`
          height: 20px;
          width: 20px;
          margin: 2px;

          & > svg {
            height: 13px;
          }
        `}

        ${(0,a.isIncludedInArray)(e,o)&&t.css`
          height: 32px;
          width: 32px;
          margin: 4px;

          & > svg {
            height: 20px;
          }
        `}
      `,"group2")};
  `}
`;e.s(["ContentTypeLabelStyled",0,c,"IconWrapper",0,y],36254)},765919,752759,e=>{"use strict";e.s(["ContentTextMapper",0,{article:"",audio:"",link:"",live:"LIVE",video:""},"cardTypesWithIcon",0,["birmingham","cambridge","chester","dundee","edinburgh","glasgow","inverness","kingston","leeds","liverpool","london","londonderry","manchester","oxford","sheffield","windsor","westminster"],"cardTypesWithImages",0,["aberdeen","ashford","belfast","birmingham","brighton","derby","derry","dundee","edinburgh","glasgow","glastonbury","inverness","kingston","lancaster","leeds","liverpool","london","milton","newcastle","newport","northampton","oxford","sheffield","somerset","southend","st-albans","wakefield","windsor","westminster","wrexham"],"lDesktop",0,["london","windsor","oxford","glasgow","westminster"],"lMobile",0,["london","windsor","oxford","glasgow","westminster"],"mDesktop",0,["lancaster","liverpool","leeds","milton"],"mMobile",0,["lancaster","liverpool","leeds","milton"],"mediaContentTypes",0,["audio","video","brand","episode"],"sDesktop",0,["edinburgh","dundee","manchester","chester"],"sMobile",0,["edinburgh","dundee","manchester","chester"],"xlDesktop",0,["birmingham"],"xlMobile",0,["birmingham"],"xsDesktop",0,["cambridge","kingston"],"xsMobile",0,["cambridge","kingston"],"xxlDesktop",0,["sheffield"],"xxlMobile",0,["sheffield"]],765919),e.s(["cardsTypesWithFullWidth",0,["london","glasgow","oxford","birmingham","westminster","sheffield","windsor","nonPlayable"],"cardsWithExtraLargeTypo",0,["birmingham","sheffield"],"cardsWithExtraSmallTypo",0,["cambridge"],"cardsWithLargeTypo",0,["glasgow","london","oxford","westminster","windsor"],"cardsWithMediumTypo",0,["leeds","liverpool","newcastle","wrexham"],"cardsWithSmallTypo",0,["belfast","cardiff","chester","derby","derry","dundee","edinburgh","ipswich","manchester"],"londonGlasgow",0,["london","glasgow","westminster"]],752759)},803011,712787,e=>{"use strict";var t=e.i(391398),a=e.i(879677),s=e.i(665624),i=e.i(65739),r=e.i(81125),l=e.i(765919),p=e.i(760814),n=e.i(339228),o=e.i(570549),d=e.i(36254),c=e.i(752759);let y=p.default.div.withConfig({displayName:"IndexCardHeading.styles__TitleWrapperStyled",componentId:"sc-c7d910a6-0"})`
  ${({$type:e})=>p.css`
    width: 100%;
    margin-right: 0;

    ${"westminster"!==e&&p.css`
      ${(0,n.applyStylesForBreakpoints)(p.css`
          margin-right: 8px;
        `,"group2")};
    `}

    ${["birmingham","kingston"].includes(e)&&p.css`
      display: grid;
      row-gap: 8px;
      margin: 0;
      place-items: center;
    `}
  `}
`,g=p.default.div.withConfig({displayName:"IndexCardHeading.styles__TitleGravityWrapper",componentId:"sc-c7d910a6-1"})`
  ${({$cardType:e})=>p.css`
    ${!["liverpool","newcastle","kingston"].includes(e)&&p.css`
      ${(0,n.applyStylesForBreakpoints)(p.css`
          min-height: 32px;
          display: flex;
          align-items: center;
        `,"group2")};
      width: 100%;
    `}

    ${"birmingham"===e&&p.css`
      display: flex;
      justify-content: center;
      align-items: center;
      text-align: center;
      ${(0,n.applyStylesForBreakpoints)(p.css`
          min-height: 32px;
          display: flex;
        `,"group2")};
      width: 100%;
    `}

    ${"cambridge"===e&&p.css`
      &:hover {
        text-decoration: underline;
      }
    `}
  `}
`,u=e=>p.css`
  ${e?p.css`
        display: flex;
        flex-direction: row;
        justify-content: flex-start;
        float: none;
      `:p.css`
        float: left;
      `}
`,m=(0,p.default)(d.IconWrapper).withConfig({displayName:"IndexCardHeading.styles__InlineIconWrapper",componentId:"sc-c7d910a6-2"})`
  ${({$contentType:e,$type:t,theme:a,$isInverse:i,$firstTitleWordLength:r})=>p.css`
    color: ${a.text.default.value};
    grid-template-columns: auto auto;
    align-items: center;
    position: relative;
    padding-left: 2px;
    margin: 0 6px 0 0;
    display: grid;
    height: auto;
    width: auto;

    ${"westminster"===t?p.css`
          ${p.css`
  ${(0,n.applyStylesForBreakpoints)(p.css`
      ${u(r>30)};
    `,"group6")};

  ${(0,n.applyStylesForBreakpoints)(p.css`
      ${u(r>30)};
    `,"group5")};

  ${(0,n.applyStylesForBreakpoints)(p.css`
      ${u(r>30)};
    `,"group4")};

  ${(0,n.applyStylesForBreakpoints)(p.css`
      ${u(r>24)};
    `,"group3")};

  ${(0,n.applyStylesForBreakpoints)(p.css`
      ${u(r>16)};
    `,"group2")};
`}
        `:p.css`
          float: left;
        `}

    ${i&&p.css`
      color: ${a.text.onInverseBG.default.value};
    `}

    ${"live"===e&&p.css`
      color: ${a.live.default.value};
    `}


    ${(0,s.isIncludedInArray)(t,l.xsDesktop)&&p.css`
      gap: 1.6px;

      & > svg {
        height: 16.7px;
        width: 16.7px;
      }
    `}

    ${(0,s.isIncludedInArray)(t,l.sDesktop)&&p.css`
      gap: 1.8px;

      & > svg {
        height: 18.3px;
        width: 18.3px;
      }
    `}

    ${(0,s.isIncludedInArray)(t,l.mDesktop)&&p.css`
      gap: 2.3px;

      & > svg {
        height: 23px;
        width: 23px;
      }
    `}

    ${(0,s.isIncludedInArray)(t,l.lDesktop)&&p.css`
      gap: 2.6px;

      & > svg {
        height: 26.7px;
        width: 26.7px;
      }
    `}

    ${(0,s.isIncludedInArray)(t,l.xlDesktop)&&p.css`
      gap: 3px;

      & > svg {
        height: 30px;
        width: 30px;
      }
    `}

    ${(0,s.isIncludedInArray)(t,l.xxlDesktop)&&p.css`
      gap: 3.5px;

      & > svg {
        height: 35px;
        width: 35px;
      }
    `}

    ${(0,n.applyStylesForBreakpoints)(p.css`
        ${(0,s.isIncludedInArray)(t,l.xsMobile)&&p.css`
          gap: 1.6px;

          & > svg {
            height: 17px;
          }
        `}

        ${(0,s.isIncludedInArray)(t,l.sMobile)&&p.css`
          gap: 1.8px;

          & > svg {
            height: 18px;
          }
        `}

        ${(0,s.isIncludedInArray)(t,l.mMobile)&&p.css`
          gap: 2px;

          & > svg {
            height: 20px;
          }
        `}

        ${(0,s.isIncludedInArray)(t,l.lMobile)&&p.css`
          gap: 2.3px;

          & > svg {
            height: 23px;
          }
        `}

        ${(0,s.isIncludedInArray)(t,l.xlMobile)&&p.css`
          gap: 2.7px;

          & > svg {
            height: 27px;
          }
        `}

        ${(0,s.isIncludedInArray)(t,l.xxlMobile)&&p.css`
          gap: 3px;

          & > svg {
            height: 30px;
          }
        `}
      `,"group2")}
  `}
`,h=p.default.h2.withConfig({displayName:"IndexCardHeading.styles__CardHeadlineStyled",componentId:"sc-c7d910a6-3"})`
  ${({theme:e,$type:t,$isInverse:a})=>p.css`
    color: ${e.text.default.value};

    ${"leeds"===t&&p.css`
      margin-bottom: 4px;
      ${(0,n.applyStylesForBreakpoints)(p.css`
          margin-bottom: 0;
        `,"group2")};
    `}

    ${(0,s.isIncludedInArray)(t,c.cardsTypesWithFullWidth)&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.large.default.bpLarge)};
      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.large.default.bpSmall)};
        `,"group2")};
    `}

    ${a&&p.css`
      color: ${e.text.onInverseBG.default.value};
    `}

    ${(0,s.isIncludedInArray)(t,c.cardsWithExtraSmallTypo)&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpSmall)};
        `,"group2")};
    `}


    ${(0,s.isIncludedInArray)(t,c.cardsWithSmallTypo)&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.small.default.bpLarge)};
      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.small.default.bpSmall)};
        `,"group2")};
    `}


    ${(0,s.isIncludedInArray)(t,c.cardsWithMediumTypo)&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.medium.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.medium.default.bpSmall)};
        `,"group2")};
    `}

    ${(0,s.isIncludedInArray)(t,c.cardsWithLargeTypo)&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.large.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.large.default.bpSmall)};
        `,"group2")};
    `}


    ${(0,s.isIncludedInArray)(t,c.cardsWithExtraLargeTypo)&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.extraLargelight.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.extraLargelight.default.bpSmall)};
        `,"group2")};
    `}

    ${("liverpool"===t||"newcastle"===t)&&p.css`
      margin-bottom: 12px;
      ${(0,o.applyTypography)(e.promoHeadline.medium.default.bpLarge)};
      ${(0,n.applyStylesForBreakpoints)(p.css`
          margin-bottom: 8px;
          ${(0,o.applyTypography)(e.promoHeadline.small.default.bpSmall)};
        `,"group2")};
    `}

    ${"sheffield"===t&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.extraLarge.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.veryLarge.default.bpLarge)};
        `,"group4")};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.extraLarge.default.bpSmall)};
        `,"group2")};
    `}

    ${"kingston"===t&&p.css`
      text-align: center;
      max-width: 930px;
      ${(0,o.applyTypography)(e.maxMode.headline.extraLarge.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          max-width: 894px;
        `,"group5")}

      ${(0,n.applyStylesForBreakpoints)(p.css`
          max-width: unset;
        `,"group4")};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.maxMode.headline.large.default.bpLarge)};
        `,"group3")};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.maxMode.headline.extraLarge.default.bpSmall)};
        `,"group2")};
    `};

    ${"newport"===t&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.large.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.small.default.bpSmall)};
        `,"group2")};
    `};

    ${"st-albans"===t&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.small.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpLarge)};
        `,"group5")};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpSmall)};
        `,"group2")};
    `};

    ${"westminster"===t&&p.css`
      overflow-wrap: anywhere;
    `}
  `};
`,x=p.default.span.withConfig({displayName:"IndexCardHeading.styles__ContentTypeLabelStyled",componentId:"sc-c7d910a6-4"})`
  ${({theme:e,$isLive:t,$type:a,$isInverse:i})=>p.css`
    color: ${e.text.default.value};
    ${(0,s.isIncludedInArray)(a,l.xsDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlinexSmall.bpLarge)}
    ${(0,s.isIncludedInArray)(a,l.sDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineSmall.bpLarge)}
    ${(0,s.isIncludedInArray)(a,l.mDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineMedium.bpLarge)}
    ${(0,s.isIncludedInArray)(a,l.lDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineLarge.bpLarge)}
    ${(0,s.isIncludedInArray)(a,l.xlDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineVeryLarge.bpLarge)}
    ${(0,s.isIncludedInArray)(a,l.xxlDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineExtraLarge.bpLarge)}
    ${(0,n.applyStylesForBreakpoints)(p.css`
        ${(0,s.isIncludedInArray)(a,l.xsDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlinexSmall.bpSmall)}
        ${(0,s.isIncludedInArray)(a,l.sDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineSmall.bpSmall)}
        ${(0,s.isIncludedInArray)(a,l.mDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineMedium.bpSmall)}
        ${(0,s.isIncludedInArray)(a,l.lDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineLarge.bpSmall)}
        ${(0,s.isIncludedInArray)(a,l.xlDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineVeryLarge.bpSmall)}
        ${(0,s.isIncludedInArray)(a,l.xxlDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineExtraLarge.bpSmall)}
      `,"group2")};
    ${i&&p.css`
      color: ${e.text.onInverseBG.default.value};
    `}
    ${t&&p.css`
      color: ${e.live.default.value};
    `};
    text-decoration: none !important;
    text-transform: uppercase;
  `}
`,$=p.default.div.withConfig({displayName:"IndexCardHeading.styles__ExternalLinkIconStyled",componentId:"sc-c7d910a6-5"})`
  display: inline-flex;
  margin-left: 5px;
`;e.s(["CardHeadlineStyled",0,h,"ContentTypeLabelStyled",0,x,"ExternalLinkIconStyled",0,$,"InlineIconWrapper",0,m,"TitleGravityWrapper",0,g,"TitleWrapperStyled",0,y],712787),e.s(["default",0,({isInverse:e,contentType:p,type:n,title:o,isLiveNow:d,isLinkExternal:c=!1})=>{let u=d?"live":p,f=d&&(0,s.isIncludedInArray)(n,l.cardTypesWithIcon),b=l.mediaContentTypes.includes(u)&&!(0,s.isIncludedInArray)(n,l.cardTypesWithImages),v=r.ContentTypeIconMapper[u],[{length:I}]=(0,a.default)(o.split(" "),"");return(0,t.jsx)(g,{$cardType:n,children:(0,t.jsxs)(y,{$type:n,children:[(f||b)&&(0,t.jsxs)(m,{$isInverse:e,$contentType:u,$type:n,$firstTitleWordLength:I,children:[v&&(0,t.jsx)(i.default,{"data-testid":"inline-icon",name:v}),"video"!==p&&(0,t.jsx)(x,{$isLive:"live"===u,$isInverse:e,$type:n,children:l.ContentTextMapper[u]})]}),(0,t.jsxs)(h,{$isInverse:e,"data-testid":"card-headline",$type:n,children:[o,c&&(0,t.jsx)($,{children:(0,t.jsx)(i.default,{"data-testid":"external-link-icon",name:"actions:external-link",height:16,width:16})})]})]})})}],803011)},130388,e=>{"use strict";var t=e.i(391398),a=e.i(65739),s=e.i(81125),i=e.i(74735),r=e.i(36254);e.s(["default",0,({hideOnMobile:e,contentType:l,hideIcon:p,type:n,dark:o,height:d=30,width:c=30})=>{let y=s.IndexCardLabelContentTypeIconMapper[l];return y?(0,t.jsx)(r.ContentTypeLabelStyled,{$hideOnMobile:e,"data-testid":i.labelId,$type:n,$dark:o,children:!p&&(0,t.jsx)(r.IconWrapper,{"data-testid":i.iconWrapperId,$type:n,children:(0,t.jsx)(a.default,{type:y,name:y,height:d,width:c})})}):null}])},376833,e=>{"use strict";var t=e.i(391398),a=e.i(84541),s=e.i(868783),i=e.i(303854),r=e.i(760814),l=e.i(339228),p=e.i(570549);let n=e=>{switch(e){case"oxford":case"liverpool":case"leeds":return["2px","0px"];default:return["0px","0px"]}},o=r.default.div.withConfig({displayName:"IndexCardMetadata.styles__MetadataStyled",componentId:"sc-10966952-0"})`
  ${({$type:e,$layout:t})=>r.css`
    margin-top: ${n(e)[1]};
    height: ${"bottom"===t?"32px":"auto"};
    align-items: center;
    display: flex;
    gap: 8px;
    ${"liverpool"===e&&"bottom"===t&&r.css`
      position: absolute;
      bottom: 0;
    `}
    ${("liverpool"===e||"leeds"===e)&&"left"===t&&r.css`
      ${(0,l.applyStylesForBreakpoints)(r.css`
          display: none;
        `,"group1","group2")}
    `}
    ${(0,l.applyStylesForBreakpoints)(r.css`
        margin-top: ${n(e)[0]};
      `,"group1","group2")}
    ${"leeds"===e&&r.css`
      margin-top: ${n(e)[2]};
      margin-bottom: 12px;
      ${(0,l.applyStylesForBreakpoints)(r.css`
          margin-top: ${n(e)[2]};
          margin-bottom: 8px;
        `,"group1","group2")}
    `}

    ${"aberdeen"===e&&r.css`
      flex-wrap: wrap;
      display: flex;
      height: auto;
    `}
  `}
`,d=r.default.span.withConfig({displayName:"IndexCardMetadata.styles__MetaDataDateStyled",componentId:"sc-10966952-1"})`
  ${({theme:e,$isInverse:t,$layout:a,$type:s})=>r.css`
    ${(0,p.applyTypography)(e.metaData.regular)};
    color: ${t?e.text.onInverseBG.lowEmpasis.value:e.text.lowEmphasis.value};
    ${("liverpool"===s||"leeds"===s)&&r.css`
      ${(0,l.applyStylesForBreakpoints)(r.css`
          display: ${"left"===a?"block":"none"};
        `,"group3","group4","group5","group6")};
      ${(0,l.applyStylesForBreakpoints)(r.css`
          display: ${"bottom"===a?"block":"none"};
        `,"group1","group2")};
    `};
  `};
`,c=r.default.span.withConfig({displayName:"IndexCardMetadata.styles__MetaDataTagStyled",componentId:"sc-10966952-2"})`
  ${({theme:e,$isInverse:t})=>r.css`
    color: ${t?e.text.onInverseBG.lowEmpasis.value:e.text.lowEmphasis.value};
    ${(0,p.applyTypography)(e.metaData.regular)};
    pointer-events: none;
  `};
`,y=r.default.div.withConfig({displayName:"IndexCardMetadata.styles__Separator",componentId:"sc-10966952-3"})`
  ${({theme:e,$type:t,$isInverse:a})=>r.css`
    background-color: ${a?e.nonInteractive.onInverseBG.lowEmphasis.value:e.nonInteractive.onDefaultBG.lowEmphasis.value};
    margin: auto 2px;
    height: 16px;
    width: 1px;
    ${("liverpool"===t||"leeds"===t)&&r.css`
      ${(0,l.applyStylesForBreakpoints)(r.css`
          display: none;
        `,"group3","group4","group5","group6")};
      ${(0,l.applyStylesForBreakpoints)(r.css`
          display: block;
        `,"group1","group2")};
    `};
  `}
`,g=({contentType:e,lastUpdated:a,formatType:s,cardType:r,isInverse:l,layout:p})=>a&&"live"!==e&&"newcastle"!==r&&"seo-archive"!==s?(0,t.jsx)(d,{suppressHydrationWarning:!0,"data-testid":"card-metadata-lastupdated",$isInverse:l,$layout:p,$type:r,children:(0,i.formatTimestamp)(a,s)}):null,u=(0,s.withCMSFallback)(({lastUpdated:e,contentType:s,isInverse:i,comments:r,cardType:l="oxford",topics:p=[],layout:n="bottom",formatType:d,isLiveNow:u=!1})=>{let m=p.find(e=>"news"!==e),h=!u&&"live"!==s&&!!e,x=["radio"].includes(s)||"seo-archive"===d,$=!["newport","liverpool"].includes(l);return x?null:(0,t.jsxs)(o,{$type:l,$layout:n,children:[h&&(0,t.jsx)(g,{lastUpdated:e,formatType:d,isInverse:i,cardType:l,layout:n}),$&&!!p.length&&e&&"bottom"===n&&"live"!==s&&"newcastle"!==l&&(0,t.jsx)(y,{$type:l,"data-testid":"card-metadata-separator",$isInverse:i}),$&&!!p.length&&"bottom"===n&&!!m&&(0,t.jsx)(c,{"data-testid":"card-metadata-tag",$isInverse:i,children:m}),r&&"bottom"===n&&(0,t.jsx)(a.default,{icon:"participate:comments",text:r.toString(),iconPosition:"right",type:"unboxed"})]})},({lastUpdated:e,contentType:s,isInverse:i,comments:r,cardType:l="oxford",topics:p=[],layout:n="bottom",formatType:d})=>{let u=p.find(e=>"news"!==e),m=!["newport","liverpool"].includes(l);return(0,t.jsxs)(o,{$type:l,$layout:n,children:[(0,t.jsx)(g,{lastUpdated:e,formatType:d,isInverse:i,cardType:l,layout:n,contentType:s}),m&&!!p.length&&e&&"bottom"===n&&"live"!==s&&(0,t.jsx)(y,{$type:l,"data-testid":"card-metadata-separator",$isInverse:i}),m&&!!p.length&&"bottom"===n&&!!u&&(0,t.jsx)(c,{"data-testid":"card-metadata-tag",$isInverse:i,children:u}),r&&"bottom"===n&&(0,t.jsx)(a.default,{icon:"participate:comments",text:r.toString(),iconPosition:"right",type:"unboxed"})]})});e.s(["default",0,u],376833)},693858,e=>{"use strict";var t=e.i(391398),a=e.i(893409),s=e.i(65739),i=e.i(81125),r=e.i(765919),l=e.i(760814),p=e.i(665624),n=e.i(339228),o=e.i(570549),d=e.i(752759);let c=l.default.div.withConfig({displayName:"IndexCardLink.styles__IndexCardLinkStyled",componentId:"sc-bad2581e-0"})`
  display: flex;
  gap: 5px;
`,y=l.default.h4.withConfig({displayName:"IndexCardLink.styles__LinkHeadlineStyled",componentId:"sc-bad2581e-1"})`
  ${({theme:e,$type:t,$isInverse:a})=>l.css`
    ${(0,p.isIncludedInArray)(t,d.londonGlasgow)&&l.css`
      color: ${a?e.text.onInverseBG.default.value:e.text.default.value};

      &:hover {
        text-decoration: underline;
      }
      ${(0,n.applyStylesForBreakpoints)(l.css`
          ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpSmall)};
        `,"group2")}
      ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpLarge)};
    `};

    ${"kingston"===t&&l.css`
      &:hover {
        text-decoration: underline;
      }
    `}
  `}
`,g=l.default.div.withConfig({displayName:"IndexCardLink.styles__IconWrapperStyled",componentId:"sc-bad2581e-2"})`
  ${({theme:e,$contentType:t,$isInverse:a,$type:s})=>l.css`
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 20px;
    height: 20px;

    ${a&&l.css`
      color: ${e.text.onInverseBG.default.value};
    `}

    ${"live"===t&&l.css`
      color: ${e.live.default.value};

      & > svg {
        height: 16px;
        width: 16px;
      }
    `}

    ${("article"===t||"link"===t)&&l.css`
      & > svg {
        scale: calc(2 / 3);
      }
    `}

    ${"video"===t&&l.css`
      & > svg {
        height: 12px;
        width: 12px;
      }
    `}


    ${"kingston"===s&&l.css`
      margin-top: 3px;

      ${(0,n.applyStylesForBreakpoints)(l.css`
          margin-top: 2px;
        `,"group2")};
    `}
  `}
`,u=l.default.span.withConfig({displayName:"IndexCardLink.styles__ContentTypeLabelStyled",componentId:"sc-bad2581e-3"})`
  ${({theme:e,$isLive:t,$isInverse:a})=>l.css`
    color: ${e.text.default.value};
    margin-right: 5px;
    ${(0,o.applyTypography)(e.kicker.indexcardHeadlinexSmall.bpLarge)}

    ${(0,n.applyStylesForBreakpoints)(l.css`
        ${(0,o.applyTypography)(e.kicker.indexcardHeadlinexSmall.bpSmall)}
      `,"group2")};

    ${a&&l.css`
      color: ${e.text.onInverseBG.default.value};
    `}

    ${t&&l.css`
      color: ${e.live.default.value};
    `};
  `}
`;e.s(["default",0,({url:e,headline:l,type:p="article",isLiveNow:n,cardType:o,isInverse:d})=>{let m="live"===p,h=m&&!n?"article":p,x=i.ContentTypeIconMapper[h],$=r.ContentTextMapper[p];return(0,t.jsx)(a.default,{analyticsProps:{item_name:`IndexCardLink - ${o}`},href:e,children:(0,t.jsxs)(c,{children:[x&&(0,t.jsx)(g,{$contentType:h,$isInverse:d,$type:o,children:(0,t.jsx)(s.default,{"data-testid":"inline-icon",name:x})}),(0,t.jsxs)(y,{"data-testid":"card-related-headline",$isInverse:d,$type:o,children:[!!$&&(!m||n)&&(0,t.jsx)(u,{$isLive:m,$isInverse:d,children:$}),l]})]})})}],693858)},674175,e=>{"use strict";var t=e.i(391398),a=e.i(693858),s=e.i(760814),i=e.i(339228),r=e.i(570549);let l=s.default.div.withConfig({displayName:"IndexCardLinks.styles__LinkWrapperStyled",componentId:"sc-2ebd23b4-0"})`
  ${({$type:e,$layout:t,$columns:a,theme:l,$isInverse:p})=>s.css`
    display: grid;
    ${("london"===e||"westminster"===e)&&"separate"===t&&s.css`
      background-color: ${p?l.container.onInverseBG2.value:"transparent"};
      grid-template-columns: repeat(${a}, 1fr);
      justify-items: center;
      align-items: center;
      display: none;

      ${1===a&&s.css`
        justify-items: start;
      `}

      & > * {
        border-right: 1px solid
          ${p?l.divider.onInverseBG.lowEmphasis.value:l.divider.lowEmphasis.value};
        padding-right: 8px;
        padding-left: 16px;
      }

      & :last-child {
        border-right: none;
      }

      & :first-child {
        padding-left: 0;
      }

      ${(0,i.applyStylesForBreakpoints)(s.css`
          display: grid;
        `,"group4")}

      ${(0,i.applyStylesForBreakpoints)(s.css`
          display: none;
        `,"group2")}
    `}

    ${"london"===e&&"withText"===t&&s.css`
      & > * {
        border-top: 1px solid
          ${p?l.divider.onInverseBG.lowEmphasis.value:l.divider.lowEmphasis.value};
        padding-bottom: 12px;
        padding-right: 8px;
        padding-top: 12px;
      }
    `}


    ${"westminster"===e&&s.css`
      align-items: center;
      display: grid;
      gap: 16px;
    `}


    ${"london"===e&&"withText"===t&&s.css`
      align-items: center;

      & > * {
        padding-bottom: 12px;
        padding-right: 8px;
        padding-top: 12px;
      }

      ${(0,i.applyStylesForBreakpoints)(s.css`
          display: none;
        `,"group3","group4")}

      ${(0,i.applyStylesForBreakpoints)(s.css`
          display: grid;
        `,"group2")}
    `}

    ${"glasgow"===e&&"separate"===t&&s.css`
      padding-bottom: 16px;
      border-bottom: 2px solid ${l.divider.mediumEmphasis.value};
      grid-template-columns: repeat(${a}, 1fr);
      justify-items: center;
      align-items: center;

      & > * {
        border-right: 1px solid ${l.divider.lowEmphasis.value};
        padding-right: 8px;
        padding-left: 16px;
      }

      & :last-child {
        border-right: none;
        padding-bottom: 0;
      }

      & :first-child {
        padding-left: 0;
        padding-top: 0;
      }

      ${(0,i.applyStylesForBreakpoints)(s.css`
          & > * {
            border-right: none;
            border-bottom: 1px solid ${l.divider.lowEmphasis.value};
            padding-bottom: 12px;
            padding-right: 8px;
            padding-top: 12px;
            padding-left: 0;
          }

          & > div:last-of-type {
            border-bottom: none;
          }

          grid-template-columns: 1fr;
          justify-items: stretch;
          display: grid;
        `,"group3")}
    `}

    ${"glasgow"===e&&"withText"===t&&s.css`
      display: none;
    `}

    ${"kingston"===e&&s.css`
      row-gap: 16px;

      > * {
        padding-bottom: 24px;
        ${(0,r.applyTypography)(l.maxMode.contextLinks.default.bpLarge)}

        &:not(:last-child) {
          border-bottom: 1px solid ${l.divider.lowEmphasis.value};
        }

        ${(0,i.applyStylesForBreakpoints)(s.css`
            ${(0,r.applyTypography)(l.maxMode.contextLinks.default.bpSmall)}
          `,"group2")}
      }
    `}
  `};
`;e.s(["default",0,({relatedUrls:e,layout:s,cardType:i,isInverse:r})=>(0,t.jsx)(l,{"data-testid":"card-relatedUrls",$columns:e?.length,$isInverse:r,$layout:s,$type:i,children:e.map((e,s)=>(0,t.jsx)(a.default,{...e,isInverse:r,cardType:i},s))})],674175)},474891,e=>{"use strict";var t=e.i(391398),a=e.i(191788),s=e.i(893409),i=e.i(459949),r=e.i(868783),l=e.i(179286),p=e.i(130388),n=e.i(803011),o=e.i(376833);let d="westminster",c="card-media-wrapper",y="card-text-wrapper",g="card-description",u="card-media";var m=e.i(760814),h=e.i(339228),x=e.i(570549),$=e.i(222009);let f=m.default.p.withConfig({displayName:"Westminster.styles__DescriptionStyled",componentId:"sc-348bb4b5-0"})`
  ${({theme:e,$isInverse:t})=>m.css`
    ${(0,x.applyTypography)(e.promoDescription.regular.bpLarge)};
    color: ${t?e.text.onInverseBG.default.value:e.text.default.value};
    margin-bottom: 4px;

    ${(0,h.applyStylesForBreakpoints)(m.css`
        ${(0,x.applyTypography)(e.promoDescription.regular.bpSmall)};
        margin-bottom: 0;
      `,"group2")}
  `}
`,b=m.default.div.withConfig({displayName:"Westminster.styles__MediaStyled",componentId:"sc-348bb4b5-1"})`
  height: 100%;
  width: 100%;

  img {
    aspect-ratio: 16 / 9;
    object-fit: cover;
  }

  /* TODO use mixin */
  ${(0,h.applyStylesForBreakpoints)(m.css`
      width: calc(100% + 32px);
      margin-right: -16px;
      margin-left: -16px;
    `,"group2")}
`,v=m.default.div.withConfig({displayName:"Westminster.styles__CardStyled",componentId:"sc-348bb4b5-2"})`
  ${({theme:e,$isInverse:t})=>m.css`
    grid-template-columns: 1fr;
    background-color: ${t?e.container.onInverseBG2.value:"transparent"};
    position: relative;
    padding: 0;
    margin: 0;
    gap: 12px;
    display: grid;

    &:hover {
      img {
        opacity: 0.8;
      }

      h2 {
        text-decoration: underline;
      }
    }

    ${(0,h.applyStylesForBreakpoints)(m.css`
        margin: 0 -16px;
        padding: 0 16px;
      `,"group2")}
  `}
`,I=m.default.div.withConfig({displayName:"Westminster.styles__IndexCardLinksWrapperStyled",componentId:"sc-348bb4b5-3"})`
  justify-self: left;
`,k=m.default.div.withConfig({displayName:"Westminster.styles__CardWrapperStyled",componentId:"sc-348bb4b5-4"})`
  ${({theme:e,$isInverse:t})=>m.css`
    background-color: ${t?e.container.onInverseBG2.value:"transparent"};
    align-items: stretch;
    position: relative;
    display: grid;
    gap: 16px;
  `}

  a:not(${I} a)::before {
    content: '';
    position: absolute;
    inset: 0;
    ${(0,$.applyZIndex)("level0")};
  }

  ${I} a {
    position: relative;
    ${(0,$.applyZIndex)("level1")};
  }
`,w=m.default.div.withConfig({displayName:"Westminster.styles__MediaWrapperStyled",componentId:"sc-348bb4b5-5"})`
  position: relative;
  align-self: start;
`,S=m.default.div.withConfig({displayName:"Westminster.styles__TextWrapperStyled",componentId:"sc-348bb4b5-6"})`
  ${({$links:e})=>m.css`
    gap: 12px;
    display: grid;

    ${e>0&&m.css`
      align-content: start;
      align-items: start;
    `}

    ${0===e&&m.css`
      align-content: center;
      align-items: center;
    `}
  `}
`,T=m.default.hr.withConfig({displayName:"Westminster.styles__SeparatorStyled",componentId:"sc-348bb4b5-7"})`
  ${({theme:e})=>m.css`
    height: 1px;
    margin: 0;
    border: none;
    background-color: ${e.divider.lowEmphasis.value};
    display: none;

    ${(0,h.applyStylesForBreakpoints)(m.css`
        display: block;
      `,"group2")};
  `}
`;var C=e.i(674175);let L=(0,r.withCMSFallback)((0,a.memo)(({description:e,relatedUrls:a=[],isLiveNow:r,isInverse:m,metadata:h,testId:x="",title:$,image:C,href:L,collectionAnalytics:j})=>{let{contentType:B="article"}=h,F=j?`${d}:${j}`:d,_=a.map(e=>({...e,type:e.type||"article"}));return(0,t.jsxs)(k,{$isInverse:m,"data-testid":`westminster-${B}`,children:[(0,t.jsxs)(v,{"data-testid":`${x}${d}`,$isInverse:m,children:[C&&(0,t.jsxs)(w,{"data-testid":c,children:[(0,t.jsx)(b,{"data-testid":u,children:(0,t.jsx)(l.default,{...C,cardType:F,isInverse:m})}),(0,t.jsx)(p.default,{contentType:B,type:d})]}),(0,t.jsxs)(S,{$links:a?.length||0,"data-testid":y,children:[(0,t.jsx)(s.default,{href:L,children:$&&(0,t.jsx)(n.default,{contentType:B,isLiveNow:r,isInverse:m,title:$,type:d})}),e&&(0,t.jsx)(f,{"data-testid":g,$isInverse:m,children:e}),h&&(0,t.jsx)(o.default,{...h,isInverse:m,cardType:d,layout:"bottom",href:L}),_&&!!_.length&&(0,t.jsx)(I,{children:(0,t.jsx)(i.IndexCardLinks,{relatedUrls:_,isInverse:m,layout:"withText",cardType:d})})]})]}),(0,t.jsx)(T,{})]})}),({description:e,relatedUrls:a,isLiveNow:i,isInverse:r,metadata:m,testId:h="",title:x,image:$,href:I,collectionAnalytics:L})=>{let{contentType:j="article"}=m,B=L?`${d}:${L}`:d;return(0,t.jsxs)(k,{$isInverse:r,"data-testid":`westminster-${j}`,children:[(0,t.jsx)(s.default,{href:I,children:(0,t.jsxs)(v,{"data-testid":`${h}${d}`,$isInverse:r,children:[$&&(0,t.jsxs)(w,{"data-testid":c,children:[(0,t.jsx)(b,{"data-testid":u,children:(0,t.jsx)(l.default,{...$,cardType:B,isInverse:r})}),(0,t.jsx)(p.default,{contentType:j,type:d})]}),(0,t.jsxs)(S,{$links:a?.length||0,"data-testid":y,children:[x&&(0,t.jsx)(n.default,{contentType:j,isLiveNow:i,isInverse:r,title:x,type:d}),e&&(0,t.jsx)(f,{"data-testid":g,$isInverse:r,children:e}),m&&(0,t.jsx)(o.default,{...m,isInverse:r,cardType:d,layout:"bottom",href:I}),a&&(0,t.jsx)(C.default,{relatedUrls:a,isInverse:r,layout:"withText",cardType:d})]})]})}),(0,t.jsx)(T,{})]})});e.s(["default",0,L],474891)},878642,e=>{e.n(e.i(474891))}]);