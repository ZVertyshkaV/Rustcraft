# Дизассемблер SPIR-V: имена опкодов вместо номеров.
param([string]$Path = 'full.spv', [int]$From = 1, [int]$To = 999999)

$names = @{}
function Add-Op([int]$code, [string]$name) { $script:names[$code] = $name }

Add-Op 1 'OpUndef'; Add-Op 2 'OpSourceContinued'; Add-Op 3 'OpSource'
Add-Op 4 'OpSourceExtension'; Add-Op 5 'OpName'; Add-Op 6 'OpMemberName'
Add-Op 7 'OpString'; Add-Op 10 'OpExtension'; Add-Op 11 'OpExtInstImport'
Add-Op 12 'OpExtInst'; Add-Op 14 'OpMemoryModel'; Add-Op 15 'OpEntryPoint'
Add-Op 16 'OpExecutionMode'; Add-Op 17 'OpCapability'
Add-Op 19 'OpTypeVoid'; Add-Op 20 'OpTypeBool'; Add-Op 21 'OpTypeInt'
Add-Op 22 'OpTypeFloat'; Add-Op 23 'OpTypeVector'; Add-Op 24 'OpTypeMatrix'
Add-Op 25 'OpTypeImage'; Add-Op 26 'OpTypeSampler'; Add-Op 27 'OpTypeSampledImage'
Add-Op 28 'OpTypeArray'; Add-Op 29 'OpTypeRuntimeArray'; Add-Op 30 'OpTypeStruct'
Add-Op 31 'OpTypeOpaque'; Add-Op 32 'OpTypePointer'; Add-Op 33 'OpTypeFunction'
Add-Op 41 'OpConstantTrue'; Add-Op 42 'OpConstantFalse'; Add-Op 43 'OpConstant'
Add-Op 44 'OpConstantComposite'; Add-Op 45 'OpConstantSampler'
Add-Op 46 'OpConstantNull'
Add-Op 54 'OpFunction'; Add-Op 55 'OpFunctionParameter'
Add-Op 56 'OpFunctionEnd'; Add-Op 57 'OpFunctionCall'
Add-Op 59 'OpVariable'; Add-Op 60 'OpImageTexelPointer'; Add-Op 61 'OpLoad'
Add-Op 62 'OpStore'; Add-Op 63 'OpCopyMemory'; Add-Op 64 'OpCopyMemorySized'
Add-Op 65 'OpAccessChain'; Add-Op 66 'OpInBoundsAccessChain'
Add-Op 67 'OpPtrAccessChain'; Add-Op 68 'OpArrayLength'
Add-Op 70 'OpInBoundsPtrAccessChain'; Add-Op 71 'OpDecorate'
Add-Op 72 'OpDecorate'; Add-Op 73 'OpMemberDecorate'
Add-Op 74 'OpDecorationGroup'; Add-Op 75 'OpGroupDecorate'
Add-Op 76 'OpGroupMemberDecorate'; Add-Op 77 'OpVectorExtractDynamic'
Add-Op 78 'OpVectorInsertDynamic'; Add-Op 79 'OpVectorShuffle'
Add-Op 80 'OpCompositeConstruct'; Add-Op 81 'OpCompositeExtract'
Add-Op 82 'OpCompositeInsert'; Add-Op 83 'OpCopyObject'
Add-Op 84 'OpTranspose'; Add-Op 85 'OpSampledImage'
Add-Op 86 'OpImageSampleImplicitLod'; Add-Op 87 'OpImageSampleExplicitLod'
Add-Op 88 'OpImageSampleDrefImplicitLod'; Add-Op 89 'OpImageSampleDrefExplicitLod'
Add-Op 90 'OpImageSampleProjImplicitLod'; Add-Op 91 'OpImageSampleProjExplicitLod'
Add-Op 95 'OpIAdd'; Add-Op 96 'OpFAdd'; Add-Op 97 'OpISub'; Add-Op 98 'OpFSub'
Add-Op 99 'OpIMul'; Add-Op 100 'OpFMul'; Add-Op 101 'OpUDiv'; Add-Op 102 'OpSDiv'
Add-Op 103 'OpFDiv'; Add-Op 104 'OpUMod'; Add-Op 105 'OpSRem'; Add-Op 106 'OpSMod'
Add-Op 107 'OpFRem'; Add-Op 108 'OpFMod'; Add-Op 109 'OpVectorTimesScalar'
Add-Op 110 'OpMatrixTimesScalar'; Add-Op 111 'OpVectorTimesMatrix'
Add-Op 112 'OpMatrixTimesVector'; Add-Op 113 'OpMatrixTimesMatrix'
Add-Op 114 'OpOuterProduct'; Add-Op 115 'OpDot'
Add-Op 116 'OpIAddCarry'; Add-Op 117 'OpISubBorrow'; Add-Op 118 'OpUMulExtended'
Add-Op 119 'OpSMulExtended'; Add-Op 120 'OpAny'; Add-Op 121 'OpAll'
Add-Op 122 'OpIsNan'; Add-Op 123 'OpIsInf'; Add-Op 124 'OpIsFinite'
Add-Op 125 'OpIsNormal'; Add-Op 126 'OpSignBitSet'; Add-Op 127 'OpLessOrGreater'
Add-Op 128 'OpIEqual'; Add-Op 129 'OpINotEqual'; Add-Op 130 'OpUGreaterThan'
Add-Op 131 'OpSGreaterThan'; Add-Op 132 'OpUGreaterThanEqual'
Add-Op 133 'OpSGreaterThanEqual'; Add-Op 134 'OpULessThan'
Add-Op 135 'OpSLessThan'; Add-Op 136 'OpULessThanEqual'
Add-Op 137 'OpSLessThanEqual'; Add-Op 138 'OpFOrdEqual'
Add-Op 139 'OpFUnordEqual'; Add-Op 140 'OpFOrdNotEqual'
Add-Op 141 'OpFUnordNotEqual'; Add-Op 142 'OpFOrdLessThan'
Add-Op 143 'OpFUnordLessThan'; Add-Op 144 'OpFOrdGreaterThan'
Add-Op 145 'OpFUnordGreaterThan'; Add-Op 146 'OpFOrdLessThanEqual'
Add-Op 147 'OpFUnordLessThanEqual'; Add-Op 148 'OpFOrdGreaterThanEqual'
Add-Op 149 'OpFUnordGreaterThanEqual'
Add-Op 150 'OpShiftRightLogical'; Add-Op 151 'OpShiftRightArithmetic'
Add-Op 152 'OpShiftLeftLogical'; Add-Op 153 'OpBitwiseOr'
Add-Op 154 'OpBitwiseXor'; Add-Op 155 'OpBitwiseAnd'; Add-Op 156 'OpNot'
Add-Op 157 'OpBitFieldInsert'; Add-Op 158 'OpBitFieldSExtract'
Add-Op 159 'OpBitFieldUExtract'; Add-Op 160 'OpBitReverse'
Add-Op 161 'OpBitCount'
Add-Op 164 'OpSelect'; Add-Op 167 'OpSNegate'; Add-Op 168 'OpFNegate'
Add-Op 169 'OpIAdd'; Add-Op 170 'OpConvertFToU'; Add-Op 171 'OpConvertFToS'
Add-Op 172 'OpConvertSToF'; Add-Op 173 'OpConvertUToF'; Add-Op 174 'OpUConvert'
Add-Op 175 'OpSConvert'; Add-Op 176 'OpFConvert'; Add-Op 177 'OpQuantizeToF16'
Add-Op 178 'OpConvertPtrToU'; Add-Op 179 'OpSatConvertSToU'
Add-Op 180 'OpSatConvertUToS'; Add-Op 181 'OpConvertUToPtr'
Add-Op 182 'OpPtrCastToGeneric'; Add-Op 183 'OpGenericCastToPtr'
Add-Op 184 'OpBitcast'; Add-Op 185 'OpSNegate'
Add-Op 245 'OpPhi'; Add-Op 246 'OpLoopMerge'; Add-Op 247 'OpSelectionMerge'
Add-Op 248 'OpLabel'; Add-Op 249 'OpBranch'; Add-Op 250 'OpBranchConditional'
Add-Op 251 'OpSwitch'; Add-Op 252 'OpKill'; Add-Op 253 'OpReturn'
Add-Op 254 'OpReturnValue'; Add-Op 255 'OpUnreachable'
Add-Op 256 'OpLifetimeStart'; Add-Op 257 'OpLifetimeStop'

$decor = @{ 1='SpecId'; 2='Block'; 3='BufferBlock'; 4='RowMajor'; 5='ColMajor';
    6='ArrayStride'; 7='MatrixStride'; 11='BuiltIn'; 17='Location'; 21='Binding';
    22='DescriptorSet'; 23='Offset'; 35='NonWritable'; 40='NonReadable' }

$b = [System.IO.File]::ReadAllBytes((Resolve-Path $Path))
$n = $b.Length / 4
$i = 5; $num = 0
$lines = New-Object System.Collections.Generic.List[string]
while ($i -lt $n) {
    $w = [BitConverter]::ToUInt32($b, $i * 4); $wc = $w -shr 16; $op = $w -band 0xFFFF
    $num++
    if ($wc -le 0) { break }
    $name = if ($names.ContainsKey($op)) { $names[$op] } else { "op_0x{0:X}" -f $op }
    $parts = @()
    for ($k = 1; $k -lt $wc; $k++) { $parts += [BitConverter]::ToUInt32($b, ($i + $k) * 4) }
    if ($num -ge $From -and $num -le $To) {
        $extra = ''
        if ($op -eq 72 -and $parts.Count -ge 2) {
            $dn = if ($decor.ContainsKey($parts[1])) { $decor[$parts[1]] } else { "decor$($parts[1])" }
            $extra = " [$dn]"
        }
        $lines.Add(("{0,5}: {1,-24} {2}{3}" -f $num, $name, ($parts -join ' '), $extra))
    }
    $i += $wc
}
$lines.Add("--- всего инструкций: $num ---")
$lines -join "`n"
