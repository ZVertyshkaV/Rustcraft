# Дизассемблер SPIR-V: имена опкодов вместо номеров.
param([string]$Path = 'full.spv', [int]$From = 1, [int]$To = 999999)

$names = @{}


$names[1] = 'OpUndef'; $names[2] = 'OpSourceContinued'; $names[3] = 'OpSource'
$names[4] = 'OpSourceExtension'; $names[5] = 'OpName'; $names[6] = 'OpMemberName'
$names[7] = 'OpString'; $names[10] = 'OpExtension'; $names[11] = 'OpExtInstImport'
$names[12] = 'OpExtInst'; $names[14] = 'OpMemoryModel'; $names[15] = 'OpEntryPoint'
$names[16] = 'OpExecutionMode'; $names[17] = 'OpCapability'
$names[19] = 'OpTypeVoid'; $names[20] = 'OpTypeBool'; $names[21] = 'OpTypeInt'
$names[22] = 'OpTypeFloat'; $names[23] = 'OpTypeVector'; $names[24] = 'OpTypeMatrix'
$names[25] = 'OpTypeImage'; $names[26] = 'OpTypeSampler'; $names[27] = 'OpTypeSampledImage'
$names[28] = 'OpTypeArray'; $names[29] = 'OpTypeRuntimeArray'; $names[30] = 'OpTypeStruct'
$names[31] = 'OpTypeOpaque'; $names[32] = 'OpTypePointer'; $names[33] = 'OpTypeFunction'
$names[41] = 'OpConstantTrue'; $names[42] = 'OpConstantFalse'; $names[43] = 'OpConstant'
$names[44] = 'OpConstantComposite'; $names[45] = 'OpConstantSampler'
$names[46] = 'OpConstantNull'
$names[54] = 'OpFunction'; $names[55] = 'OpFunctionParameter'
$names[56] = 'OpFunctionEnd'; $names[57] = 'OpFunctionCall'
$names[59] = 'OpVariable'; $names[60] = 'OpImageTexelPointer'; $names[61] = 'OpLoad'
$names[62] = 'OpStore'; $names[63] = 'OpCopyMemory'; $names[64] = 'OpCopyMemorySized'
$names[65] = 'OpAccessChain'; $names[66] = 'OpInBoundsAccessChain'
$names[67] = 'OpPtrAccessChain'; $names[68] = 'OpArrayLength'
$names[70] = 'OpInBoundsPtrAccessChain'; $names[71] = 'OpDecorate'
$names[72] = 'OpDecorate'; $names[73] = 'OpMemberDecorate'
$names[74] = 'OpDecorationGroup'; $names[75] = 'OpGroupDecorate'
$names[76] = 'OpGroupMemberDecorate'; $names[77] = 'OpVectorExtractDynamic'
$names[78] = 'OpVectorInsertDynamic'; $names[79] = 'OpVectorShuffle'
$names[81] = 'OpCompositeConstruct'; $names[82] = 'OpCompositeExtract'
$names[83] = 'OpCompositeInsert'; $names[84] = 'OpCopyObject'
$names[84] = 'OpTranspose'; $names[85] = 'OpSampledImage'
$names[86] = 'OpImageSampleImplicitLod'; $names[87] = 'OpImageSampleExplicitLod'
$names[88] = 'OpImageSampleDrefImplicitLod'; $names[89] = 'OpImageSampleDrefExplicitLod'
$names[90] = 'OpImageSampleProjImplicitLod'; $names[91] = 'OpImageSampleProjExplicitLod'
$names[95] = 'OpIAdd'; $names[96] = 'OpFAdd'; $names[97] = 'OpISub'; $names[98] = 'OpFSub'
$names[99] = 'OpIMul'; $names[100] = 'OpFMul'; $names[101] = 'OpUDiv'; $names[102] = 'OpSDiv'
$names[103] = 'OpFDiv'; $names[104] = 'OpUMod'; $names[105] = 'OpSRem'; $names[106] = 'OpSMod'
$names[107] = 'OpFRem'; $names[108] = 'OpFMod'; $names[109] = 'OpVectorTimesScalar'
$names[110] = 'OpMatrixTimesScalar'; $names[111] = 'OpVectorTimesMatrix'
$names[112] = 'OpMatrixTimesVector'; $names[113] = 'OpMatrixTimesMatrix'
$names[114] = 'OpOuterProduct'; $names[115] = 'OpDot'
$names[116] = 'OpIAddCarry'; $names[117] = 'OpISubBorrow'; $names[118] = 'OpUMulExtended'
$names[119] = 'OpSMulExtended'; $names[120] = 'OpAny'; $names[121] = 'OpAll'
$names[122] = 'OpIsNan'; $names[123] = 'OpIsInf'; $names[124] = 'OpIsFinite'
$names[125] = 'OpIsNormal'; $names[126] = 'OpSignBitSet'; $names[127] = 'OpLessOrGreater'
$names[128] = 'OpIEqual'; $names[129] = 'OpINotEqual'; $names[130] = 'OpUGreaterThan'
$names[131] = 'OpSGreaterThan'; $names[132] = 'OpUGreaterThanEqual'
$names[133] = 'OpSGreaterThanEqual'; $names[134] = 'OpULessThan'
$names[135] = 'OpSLessThan'; $names[136] = 'OpULessThanEqual'
$names[137] = 'OpSLessThanEqual'; $names[138] = 'OpFOrdEqual'
$names[139] = 'OpFUnordEqual'; $names[140] = 'OpFOrdNotEqual'
$names[141] = 'OpFUnordNotEqual'; $names[142] = 'OpFOrdLessThan'
$names[143] = 'OpFUnordLessThan'; $names[144] = 'OpFOrdGreaterThan'
$names[145] = 'OpFUnordGreaterThan'; $names[146] = 'OpFOrdLessThanEqual'
$names[147] = 'OpFUnordLessThanEqual'; $names[148] = 'OpFOrdGreaterThanEqual'
$names[149] = 'OpFUnordGreaterThanEqual'
$names[150] = 'OpShiftRightLogical'; $names[151] = 'OpShiftRightArithmetic'
$names[152] = 'OpShiftLeftLogical'; $names[153] = 'OpBitwiseOr'
$names[154] = 'OpBitwiseXor'; $names[155] = 'OpBitwiseAnd'; $names[156] = 'OpNot'
$names[157] = 'OpBitFieldInsert'; $names[158] = 'OpBitFieldSExtract'
$names[159] = 'OpBitFieldUExtract'; $names[160] = 'OpBitReverse'
$names[161] = 'OpBitCount'
$names[164] = 'OpSelect'; $names[167] = 'OpSNegate'; $names[168] = 'OpFNegate'
$names[169] = 'OpIAdd'; $names[170] = 'OpConvertFToU'; $names[171] = 'OpConvertFToS'
$names[172] = 'OpConvertSToF'; $names[173] = 'OpConvertUToF'; $names[174] = 'OpUConvert'
$names[175] = 'OpSConvert'; $names[176] = 'OpFConvert'; $names[177] = 'OpQuantizeToF16'
$names[178] = 'OpConvertPtrToU'; $names[179] = 'OpSatConvertSToU'
$names[180] = 'OpSatConvertUToS'; $names[181] = 'OpConvertUToPtr'
$names[182] = 'OpPtrCastToGeneric'; $names[183] = 'OpGenericCastToPtr'
$names[184] = 'OpBitcast'; $names[185] = 'OpSNegate'
$names[245] = 'OpPhi'; $names[246] = 'OpLoopMerge'; $names[247] = 'OpSelectionMerge'
$names[248] = 'OpLabel'; $names[249] = 'OpBranch'; $names[250] = 'OpBranchConditional'
$names[251] = 'OpSwitch'; $names[252] = 'OpKill'; $names[253] = 'OpReturn'
$names[254] = 'OpReturnValue'; $names[255] = 'OpUnreachable'
$names[256] = 'OpLifetimeStart'; $names[257] = 'OpLifetimeStop'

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
    # Ключи таблицы — [int32], а $op приходит [uint32]: хеш их не сопоставляет,
    # поэтому приводим тип явно.
    $opKey = [int]$op
    $name = if ($names.ContainsKey($opKey)) { $names[$opKey] } else { "op_0x{0:X}" -f $op }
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



