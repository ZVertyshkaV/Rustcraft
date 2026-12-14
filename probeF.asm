OpCapability Shader
OpMemoryModel Logical GLSL450
OpEntryPoint GLCompute %main "main"
OpExecutionMode %main LocalSize 1 1 1
OpDecorate %blk BufferBlock
OpMemberDecorate %blk 0 Offset 0
OpDecorate %arr ArrayStride 4
OpDecorate %v DescriptorSet 0
OpDecorate %v Binding 0
%void = OpTypeVoid
%fn = OpTypeFunction %void
%u32 = OpTypeInt 32 0
%arr = OpTypeRuntimeArray %u32
%blk = OpTypeStruct %arr
%pblk = OpTypePointer Uniform %blk
%parr = OpTypePointer Uniform %arr
%pu = OpTypePointer Uniform %u32
%v = OpVariable %pblk Uniform
%c0 = OpConstant %u32 0
%main = OpFunction %void None %fn
%l = OpLabel
%a = OpAccessChain %parr %v %c0
%b = OpAccessChain %pu %a %c0
OpReturn
OpFunctionEnd