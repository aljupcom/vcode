import React from "react";

export const QuantumLogo: React.FC<{ size?: number }> = ({ size = 24 }) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 64 64"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    className="shrink-0"
  >
    <defs>
      <linearGradient id="qv-border" x1="0" y1="0" x2="64" y2="64" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stopColor="#38BDF8" />
        <stop offset="100%" stopColor="#818CF8" />
      </linearGradient>
      <linearGradient id="qv-left" x1="16" y1="18" x2="32" y2="48" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stopColor="#38BDF8" />
        <stop offset="100%" stopColor="#0EA5E9" />
      </linearGradient>
      <linearGradient id="qv-right" x1="48" y1="18" x2="32" y2="48" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stopColor="#A78BFA" />
        <stop offset="100%" stopColor="#6366F1" />
      </linearGradient>
    </defs>
    <rect x="3" y="3" width="58" height="58" rx="14" fill="#0D1322" stroke="url(#qv-border)" strokeWidth="2.5" />
    <path d="M18 21L32 47" stroke="url(#qv-left)" strokeWidth="5.5" strokeLinecap="round" />
    <path d="M46 21L32 47" stroke="url(#qv-right)" strokeWidth="5.5" strokeLinecap="round" />
    <path d="M32 12V24M26 18H38" stroke="#E0F2FE" strokeWidth="2.6" strokeLinecap="round" />
    <circle cx="32" cy="18" r="2.6" fill="#E0F2FE" />
    <circle cx="32" cy="47" r="2.8" fill="#38BDF8" />
  </svg>
);
